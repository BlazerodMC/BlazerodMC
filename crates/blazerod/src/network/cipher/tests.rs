use super::*;
use blazerod_protocol::crypto::KeyRotation;
use cfb8::cipher::{Array, BlockModeDecrypt, BlockModeEncrypt};
use tokio::io::{AsyncReadExt, AsyncWriteExt, duplex};

#[allow(dead_code)]
#[path = "../../../tests/common/client_crypto.rs"]
mod client_crypto;

/// A socket which takes a few bytes at a time, so that writes stop half way, and the last
/// ones are left to the flush.
#[tokio::test]
async fn everything_after_the_keys_is_encrypted_whatever_the_socket_takes() {
    let mut rotation = KeyRotation::new(std::time::Duration::from_secs(60)).unwrap();
    let exchange = rotation
        .exchange(blazerod_protocol::PROTOCOL_VERSION, true)
        .unwrap();
    let mut client = client_crypto::secrets("a", exchange.salt(), exchange.public_key());
    let keys = exchange
        .finish(&client.public_key, "a", &client.integrity)
        .unwrap();
    let (ours, mut theirs) = duplex(7);
    let mut stream = Encrypted::new(ours);
    let clear: Vec<u8> = (0..3 * CHUNK + 500).map(|i| i as u8).collect();
    let sent = clear.clone();
    let peer = tokio::spawn(async move {
        let mut before = [0; 3];
        theirs.read_exact(&mut before).await.unwrap();
        let mut received = vec![0; sent.len()];
        theirs.read_exact(&mut received).await.unwrap();
        let blocks = Array::cast_slice_from_core_mut(received.as_chunks_mut::<1>().0);
        client.decryptor.decrypt_blocks(blocks);
        let mut answer = sent.clone();
        let blocks = Array::cast_slice_from_core_mut(answer.as_chunks_mut::<1>().0);
        client.encryptor.encrypt_blocks(blocks);
        theirs.write_all(&answer).await.unwrap();
        (before, received)
    });
    // A lost byte would leave both sides waiting for each other.
    let exchange = async {
        stream.write_all(b"raw").await.unwrap();
        stream.enable(keys.ciphers());
        stream.write_all(&clear).await.unwrap();
        stream.flush().await.unwrap();
        let mut answer = vec![0; clear.len()];
        stream.read_exact(&mut answer).await.unwrap();
        (answer, peer.await.unwrap())
    };
    let wait = std::time::Duration::from_secs(10);
    let (answer, (before, received)) = tokio::time::timeout(wait, exchange).await.unwrap();
    assert_eq!(answer, clear);
    assert_eq!(&before, b"raw");
    assert_eq!(received, clear);
    assert!(stream.pending.capacity() <= 2 * CHUNK);
}
