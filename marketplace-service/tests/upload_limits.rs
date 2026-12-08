use axum::body::Body;
use marketplace_service::{config::Config, error::Error, media};

#[tokio::test]
async fn oversized_stream_is_rejected_and_partial_file_removed() {
    let dir = tempfile::tempdir().unwrap();
    let config = Config {
        database_url: "unused".into(),
        accounts_url: "unused".into(),
        service_key: "s".repeat(32),
        bot_token: "test".into(),
        webhook_secret: "w".repeat(32),
        playback_secret: "p".repeat(32),
        media_dir: dir.path().into(),
        public_url: "http://localhost".into(),
        host: "127.0.0.1".into(),
        port: 8082,
        max_upload_bytes: 10,
        fee_bps: 0,
        origins: vec![],
        ffprobe: "not-needed-for-size-check".into(),
    };
    let result = media::upload(&config, Body::from(vec![0u8; 100])).await;
    assert!(matches!(result, Err(Error::TooLarge)));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
