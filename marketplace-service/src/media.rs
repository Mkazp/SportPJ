use crate::{config::Config, error::Error};
use axum::body::Body;
use futures_util::StreamExt;
use hmac::{Hmac, Mac};
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::{fs, io::AsyncWriteExt, process::Command};
use uuid::Uuid;

pub fn same_secret(expected: &str, provided: &str) -> bool {
    let Ok(mut a) = Hmac::<Sha256>::new_from_slice(expected.as_bytes()) else {
        return false;
    };
    a.update(b"marketplace-webhook");
    let Ok(mut b) = Hmac::<Sha256>::new_from_slice(provided.as_bytes()) else {
        return false;
    };
    b.update(b"marketplace-webhook");
    b.verify_slice(&a.finalize().into_bytes()).is_ok()
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Ticket {
    pub sub: Uuid,
    pub viewer: Option<Uuid>,
    pub exp: i64,
    pub nbf: i64,
    pub iss: String,
    pub aud: String,
}
pub fn sign(secret: &str, lesson: Uuid, viewer: Option<Uuid>) -> Result<String, Error> {
    let now = chrono::Utc::now().timestamp();
    encode(
        &Header::new(Algorithm::HS256),
        &Ticket {
            sub: lesson,
            viewer,
            exp: now + 300,
            nbf: now,
            iss: "marketplace".into(),
            aud: "video".into(),
        },
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|_| Error::Internal)
}
pub fn verify(secret: &str, token: &str, lesson: Uuid) -> Result<Ticket, Error> {
    let mut v = Validation::new(Algorithm::HS256);
    v.set_issuer(&["marketplace"]);
    v.set_audience(&["video"]);
    v.validate_nbf = true;
    v.leeway = 0;
    v.set_required_spec_claims(&["sub", "exp", "nbf", "iss", "aud"]);
    let t = decode::<Ticket>(token, &DecodingKey::from_secret(secret.as_bytes()), &v)
        .map_err(|_| Error::Unauthorized)?
        .claims;
    if t.sub != lesson {
        return Err(Error::Unauthorized);
    }
    Ok(t)
}
pub fn path(root: &Path, key: Uuid) -> PathBuf {
    root.join(format!("{key}.mp4"))
}

// RAII removes abandoned uploads on disconnect, timeout, invalid media and task cancellation.
struct PendingFile {
    path: PathBuf,
    committed: bool,
}
impl Drop for PendingFile {
    fn drop(&mut self) {
        if !self.committed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
pub async fn upload(c: &Config, body: Body) -> Result<(Uuid, i32, i64), Error> {
    let key = Uuid::new_v4();
    let tmp = c.media_dir.join(format!("{key}.part"));
    let mut guard = PendingFile {
        path: tmp.clone(),
        committed: false,
    };
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .await
        .map_err(|_| Error::Internal)?;
    let mut stream = body.into_data_stream();
    let mut size = 0u64;
    let write = async {
        while let Some(bytes) = stream.next().await {
            let bytes = bytes.map_err(|_| Error::BadRequest)?;
            size = size
                .checked_add(bytes.len() as u64)
                .ok_or(Error::TooLarge)?;
            if size > c.max_upload_bytes {
                return Err(Error::TooLarge);
            }
            file.write_all(&bytes).await.map_err(|_| Error::Internal)?;
        }
        file.flush().await.map_err(|_| Error::Internal)?;
        Ok::<_, Error>(())
    };
    let result = tokio::time::timeout(Duration::from_secs(1800), write)
        .await
        .map_err(|_| Error::BadRequest)?;
    drop(file);
    result?;
    let duration = probe(&c.ffprobe, &tmp).await?;
    fs::rename(&tmp, path(&c.media_dir, key))
        .await
        .map_err(|_| Error::Internal)?;
    guard.committed = true;
    Ok((key, duration, size as i64))
}
pub async fn probe(binary: &str, path: &Path) -> Result<i32, Error> {
    let mut command = Command::new(binary);
    command
        .kill_on_drop(true)
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-show_entries",
            "format=duration,format_name:stream=codec_name,codec_type",
            "-of",
            "json",
        ])
        .arg(path);
    let output = tokio::time::timeout(Duration::from_secs(30), command.output())
        .await
        .map_err(|_| Error::Validation("video probe timed out".into()))?
        .map_err(|_| Error::Unavailable)?;
    if !output.status.success() {
        return Err(Error::Validation("invalid MP4 video".into()));
    }
    let data: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| Error::Validation("invalid media metadata".into()))?;
    let duration = data["format"]["duration"]
        .as_str()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0 && *v <= 21600.0)
        .ok_or_else(|| Error::Validation("video duration must be 1..21600 seconds".into()))?;
    let format = data["format"]["format_name"].as_str().unwrap_or("");
    let h264 = data["streams"].as_array().is_some_and(|s| {
        s.iter()
            .any(|v| v["codec_type"] == "video" && v["codec_name"] == "h264")
    });
    let audio = data["streams"].as_array().is_some_and(|s| {
        s.iter()
            .all(|v| v["codec_type"] != "audio" || v["codec_name"] == "aac")
    });
    if !format.split(',').any(|v| v == "mp4") || !h264 || !audio {
        return Err(Error::Validation(
            "MP4 with H.264 video and optional AAC audio required".into(),
        ));
    }
    Ok(duration.ceil() as i32)
}
