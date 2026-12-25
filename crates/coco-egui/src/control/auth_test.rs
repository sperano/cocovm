use super::*;

const TOKEN: &str = "s3cret-token";

fn token() -> BearerToken {
    BearerToken::new(TOKEN).expect("non-blank token")
}

#[test]
fn blank_token_means_no_authentication() {
    assert_eq!(BearerToken::new(""), None);
    assert_eq!(BearerToken::new("  \t "), None);
}

#[test]
fn surrounding_whitespace_is_not_part_of_the_token() {
    assert_eq!(BearerToken::new(&format!("  {TOKEN}\n")), Some(token()));
}

#[test]
fn matching_bearer_header_is_authorized() {
    assert!(token().authorizes(Some(&format!("Bearer {TOKEN}"))));
}

#[test]
fn scheme_is_case_insensitive() {
    assert!(token().authorizes(Some(&format!("bearer {TOKEN}"))));
    assert!(token().authorizes(Some(&format!("BEARER {TOKEN}"))));
}

#[test]
fn missing_header_is_refused() {
    assert!(!token().authorizes(None));
}

#[test]
fn wrong_token_is_refused() {
    assert!(!token().authorizes(Some("Bearer s3cret-tokeN")));
    assert!(!token().authorizes(Some(&format!("Bearer {TOKEN}x"))));
    assert!(!token().authorizes(Some("Bearer s3cret")));
}

#[test]
fn other_schemes_and_bare_tokens_are_refused() {
    assert!(!token().authorizes(Some(&format!("Basic {TOKEN}"))));
    assert!(!token().authorizes(Some(TOKEN)));
    assert!(!token().authorizes(Some("Bearer ")));
    assert!(!token().authorizes(Some("Bearer")));
}

#[test]
fn debug_output_hides_the_digest() {
    assert_eq!(format!("{:?}", token()), "BearerToken(..)");
}

#[test]
fn constant_time_eq_compares_every_byte() {
    let a = [7_u8; 32];
    let mut last_differs = a;
    last_differs[31] ^= 1;
    assert!(constant_time_eq(&a, &a));
    assert!(!constant_time_eq(&a, &last_differs));
}

#[test]
fn default_access_listens_on_loopback() {
    let access = ControlAccess::default();
    assert_eq!(access.listen_ip(), Ipv4Addr::LOCALHOST);
    assert!(!access.bind_all_refused());
}

#[test]
fn token_alone_keeps_loopback() {
    let access = ControlAccess {
        token: Some(token()),
        bind_all: false,
    };
    assert_eq!(access.listen_ip(), Ipv4Addr::LOCALHOST);
}

#[test]
fn bind_all_with_a_token_listens_on_every_interface() {
    let access = ControlAccess {
        token: Some(token()),
        bind_all: true,
    };
    assert_eq!(access.listen_ip(), Ipv4Addr::UNSPECIFIED);
    assert!(!access.bind_all_refused());
}

#[test]
fn bind_all_without_a_token_is_refused_and_stays_on_loopback() {
    let access = ControlAccess {
        token: None,
        bind_all: true,
    };
    assert_eq!(access.listen_ip(), Ipv4Addr::LOCALHOST);
    assert!(access.bind_all_refused());
}
