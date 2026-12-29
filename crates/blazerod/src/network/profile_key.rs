//! `ProfilePublicKey.createValidated`: a player's chat key, which the services must have
//! signed.

use aws_lc_rs::rsa::PublicEncryptingKey;
use aws_lc_rs::signature::{
    RSA_PKCS1_2048_8192_SHA1_FOR_LEGACY_USE_ONLY as SHA1_WITH_RSA, UnparsedPublicKey,
};
use blazerod_game::game::ChatKey;

/// Whether `key` is `player`'s: an RSA key, with the signature of the services over
/// `ProfilePublicKey.Data.signedPayload` (`SHA1withRSA`).
pub fn signed(services: &[Vec<u8>], player: u128, key: &ChatKey) -> bool {
    if PublicEncryptingKey::from_der(&key.public_key).is_err() {
        return false;
    }
    let mut payload = player.to_be_bytes().to_vec();
    payload.extend(key.expires_at.to_be_bytes());
    payload.extend(&key.public_key);
    services.iter().any(|service| {
        let service = UnparsedPublicKey::new(&SHA1_WITH_RSA, service);
        service.verify(&payload, &key.key_signature).is_ok()
    })
}

#[cfg(test)]
mod tests;
