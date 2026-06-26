//! SIWS (Sign-In-With-Solana) signature verification + JWT sessions + the
//! `AuthUser` extractor for protected routes (CLAUDE.md §6).

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use chrono::Utc;
use ed25519_dalek::{Signature, VerifyingKey};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::state::AppState;

/// How long a login nonce is valid for.
pub const NONCE_TTL_SECS: i64 = 300;
/// How long an issued session token is valid for.
pub const SESSION_TTL_SECS: i64 = 24 * 60 * 60;
/// How long a signed bet/withdraw command is valid for (matches on-chain `expiry`).
pub const COMMAND_TTL_SECS: i64 = 120;

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    /// Subject: the user's wallet pubkey (base58).
    pub sub: String,
    pub iat: i64,
    pub exp: i64,
}

/// The exact human-readable message the wallet signs. Returned to the client by
/// `/auth/nonce` and rebuilt server-side at `/auth/verify`, so the two can never
/// disagree on the bytes being signed.
pub fn login_message(wallet: &str, nonce: &str) -> String {
    format!(
        "Polana wants you to sign in with your Solana account:\n{wallet}\n\n\
         Sign this message to authenticate. It will not cost any fees.\n\nNonce: {nonce}"
    )
}

/// Decode a base58 Solana pubkey into a 32-byte array.
pub fn decode_pubkey(wallet_b58: &str) -> Result<[u8; 32], AppError> {
    let bytes = bs58::decode(wallet_b58)
        .into_vec()
        .map_err(|_| AppError::BadRequest("wallet is not valid base58".into()))?;
    bytes
        .as_slice()
        .try_into()
        .map_err(|_| AppError::BadRequest("wallet pubkey must be 32 bytes".into()))
}

/// Verify that `signature_b58` is a valid ed25519 signature of the raw `message`
/// bytes by `wallet_b58`. Used for both SIWS login and signed command pre-checks.
pub fn verify_signature(wallet_b58: &str, signature_b58: &str, message: &[u8]) -> Result<(), AppError> {
    let pubkey = decode_pubkey(wallet_b58)?;
    let key = VerifyingKey::from_bytes(&pubkey)
        .map_err(|_| AppError::BadRequest("wallet pubkey is not a valid ed25519 key".into()))?;

    let sig_bytes = bs58::decode(signature_b58)
        .into_vec()
        .map_err(|_| AppError::BadRequest("signature is not valid base58".into()))?;
    let sig_arr: [u8; 64] = sig_bytes
        .as_slice()
        .try_into()
        .map_err(|_| AppError::BadRequest("signature must be 64 bytes".into()))?;
    let signature = Signature::from_bytes(&sig_arr);

    key.verify_strict(message, &signature)
        .map_err(|_| AppError::Unauthorized("signature verification failed".into()))
}

/// SIWS convenience wrapper over [`verify_signature`] for the login message.
pub fn verify_siws(wallet_b58: &str, signature_b58: &str, message: &str) -> Result<(), AppError> {
    verify_signature(wallet_b58, signature_b58, message.as_bytes())
}

/// Decode a base58 ed25519 signature into 64 bytes (for building the on-chain
/// sig-verify instruction).
pub fn decode_signature(signature_b58: &str) -> Result<[u8; 64], AppError> {
    let bytes = bs58::decode(signature_b58)
        .into_vec()
        .map_err(|_| AppError::BadRequest("signature is not valid base58".into()))?;
    bytes
        .as_slice()
        .try_into()
        .map_err(|_| AppError::BadRequest("signature must be 64 bytes".into()))
}

pub fn issue_jwt(secret: &str, wallet: &str) -> Result<String, AppError> {
    let now = Utc::now().timestamp();
    let claims = Claims {
        sub: wallet.to_string(),
        iat: now,
        exp: now + SESSION_TTL_SECS,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )
    .map_err(|e| AppError::Internal(anyhow::anyhow!(e)))
}

pub fn verify_jwt(secret: &str, token: &str) -> Result<Claims, AppError> {
    decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )
    .map(|data| data.claims)
    .map_err(|_| AppError::Unauthorized("invalid or expired token".into()))
}

/// Authenticated user, extracted from a `Authorization: Bearer <jwt>` header.
pub struct AuthUser(pub String);

#[axum::async_trait]
impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| AppError::Unauthorized("missing Authorization header".into()))?;

        let token = header
            .strip_prefix("Bearer ")
            .ok_or_else(|| AppError::Unauthorized("expected a Bearer token".into()))?;

        let claims = verify_jwt(&state.jwt_secret, token)?;
        Ok(AuthUser(claims.sub))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use rand::rngs::OsRng;

    #[test]
    fn siws_roundtrip_accepts_valid_and_rejects_tampered() {
        let sk = SigningKey::generate(&mut OsRng);
        let wallet = bs58::encode(sk.verifying_key().to_bytes()).into_string();
        let message = login_message(&wallet, "nonce-123");

        let sig = bs58::encode(sk.sign(message.as_bytes()).to_bytes()).into_string();
        assert!(verify_siws(&wallet, &sig, &message).is_ok());

        // Tampered message (different nonce) must fail.
        let other = login_message(&wallet, "nonce-456");
        assert!(verify_siws(&wallet, &sig, &other).is_err());

        // Signature from a different key must fail.
        let other_sk = SigningKey::generate(&mut OsRng);
        let bad_sig = bs58::encode(other_sk.sign(message.as_bytes()).to_bytes()).into_string();
        assert!(verify_siws(&wallet, &bad_sig, &message).is_err());
    }

    #[test]
    fn jwt_roundtrip_and_wrong_secret() {
        let token = issue_jwt("secret", "WalletABC").unwrap();
        let claims = verify_jwt("secret", &token).unwrap();
        assert_eq!(claims.sub, "WalletABC");
        assert!(verify_jwt("a-different-secret", &token).is_err());
    }
}
