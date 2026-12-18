use marketplace_service::{
    domain::{can_watch, seller_amount, validate_publication, CourseInput},
    media,
};
use uuid::Uuid;

#[test]
fn paid_media_never_leaks_to_anonymous_or_other_user() {
    let author = Uuid::from_u128(1);
    let buyer = Uuid::from_u128(2);
    assert!(!can_watch("published", 100, false, author, None, false));
    assert!(!can_watch("draft", 100, true, author, None, false));
    assert!(can_watch("published", 100, true, author, None, false));
    assert!(can_watch("published", 0, false, author, None, false));
    assert!(can_watch("draft", 100, false, author, Some(author), false));
    assert!(can_watch("archived", 100, false, author, Some(buyer), true));
    assert!(!can_watch("archived", 100, true, author, None, false));
}
#[test]
fn publication_requires_ready_videos_and_a_genuine_preview() {
    assert!(validate_publication(100, 0, 0, 0).is_err());
    assert!(validate_publication(100, 2, 1, 1).is_err());
    assert!(validate_publication(100, 2, 2, 0).is_err());
    assert!(validate_publication(100, 2, 2, 2).is_err());
    assert!(validate_publication(100, 2, 2, 1).is_ok());
    assert!(validate_publication(0, 1, 1, 0).is_ok());
}
#[test]
fn reject_bad_metadata_and_never_use_float_for_money() {
    let mut c = CourseInput {
        title: " ".into(),
        description: "Описание".into(),
        category: "strength".into(),
        level: "beginner".into(),
        price_xtr: 100,
        cover_url: None,
    };
    assert!(c.validate().is_err());
    c.title = "Курс".into();
    assert!(c.validate().is_ok());
    c.price_xtr = -1;
    assert!(c.validate().is_err());
    c.price_xtr = 100;
    c.cover_url = Some("javascript:alert(1)".into());
    assert!(c.validate().is_err());
    assert_eq!(seller_amount(101, 1000), 91);
    assert_eq!(seller_amount(101, 0), 101);
    assert_eq!(seller_amount(101, 10000), 0);
}
#[test]
fn playback_tickets_bind_lesson_signature_and_expiry() {
    let secret = "a".repeat(32);
    let id = Uuid::new_v4();
    let ticket = media::sign(&secret, id, None).unwrap();
    assert!(media::verify(&secret, &ticket, id).is_ok());
    assert!(media::verify(&secret, &ticket, Uuid::new_v4()).is_err());
    assert!(media::verify(&"b".repeat(32), &ticket, id).is_err());
    let expired = marketplace_service::media::Ticket {
        sub: id,
        viewer: None,
        exp: 1,
        nbf: 0,
        iss: "marketplace".into(),
        aud: "video".into(),
    };
    let encoded = jsonwebtoken::encode(
        &jsonwebtoken::Header::default(),
        &expired,
        &jsonwebtoken::EncodingKey::from_secret(secret.as_bytes()),
    )
    .unwrap();
    assert!(media::verify(&secret, &encoded, id).is_err());
    assert!(media::same_secret(&secret, &secret));
    assert!(!media::same_secret(&secret, "wrong"));
}
