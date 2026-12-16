//! Encodage et décodage ABI minimal : sélecteurs, sujets d'événements, mots de 32 octets.

use anyhow::{bail, Context, Result};
use primitive_types::U256;
use sha3::{Digest, Keccak256};

pub const SIG_DEPOSIT: &str = "Deposit(address,address,uint256,uint256)";
pub const SIG_WITHDRAW: &str = "Withdraw(address,address,address,uint256,uint256)";
pub const SIG_YIELD: &str = "YieldDistributed(address,uint256,uint256)";
pub const SIG_TRANSFER: &str = "Transfer(address,address,uint256)";

pub fn keccak(data: &[u8]) -> [u8; 32] {
    let mut hasher = Keccak256::new();
    hasher.update(data);
    hasher.finalize().into()
}

/// Sujet d'un événement (topic 0) au format `0x...`.
pub fn topic(signature: &str) -> String {
    format!("0x{}", hex::encode(keccak(signature.as_bytes())))
}

/// Sélecteur de fonction sur 4 octets, en hexadécimal sans préfixe.
pub fn selector(signature: &str) -> String {
    hex::encode(&keccak(signature.as_bytes())[..4])
}

pub fn decode_hex(value: &str) -> Result<Vec<u8>> {
    let raw = value.strip_prefix("0x").unwrap_or(value);
    hex::decode(raw).with_context(|| format!("hexadécimal invalide : {value}"))
}

pub fn parse_quantity(value: &str) -> Result<u64> {
    let raw = value.strip_prefix("0x").unwrap_or(value);
    u64::from_str_radix(raw, 16).with_context(|| format!("quantité invalide : {value}"))
}

/// Adresse contenue dans un mot de 32 octets (sujet indexé).
pub fn word_to_address(word: &str) -> Result<String> {
    let bytes = decode_hex(word)?;
    if bytes.len() != 32 {
        bail!("mot de 32 octets attendu, {} reçus", bytes.len());
    }
    Ok(format!("0x{}", hex::encode(&bytes[12..])))
}

/// Découpe le champ `data` d'un journal en entiers de 256 bits.
pub fn data_words(data: &str) -> Result<Vec<U256>> {
    let bytes = decode_hex(data)?;
    if bytes.len() % 32 != 0 {
        bail!(
            "données de longueur {} : pas un multiple de 32",
            bytes.len()
        );
    }
    Ok(bytes.chunks(32).map(U256::from_big_endian).collect())
}

pub fn encode_u256(value: U256) -> String {
    let mut buf = [0u8; 32];
    value.to_big_endian(&mut buf);
    hex::encode(buf)
}

pub fn decode_u256(bytes: &[u8]) -> Result<U256> {
    if bytes.len() < 32 {
        bail!(
            "réponse trop courte pour un uint256 : {} octets",
            bytes.len()
        );
    }
    Ok(U256::from_big_endian(&bytes[..32]))
}

/// Adresse normalisée en minuscules, ou erreur si le format n'est pas `0x` suivi de 40 caractères hexadécimaux.
pub fn normalize_address(value: &str) -> Result<String> {
    let raw = value.strip_prefix("0x").unwrap_or("");
    if raw.len() != 40 || !raw.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("adresse invalide : {value}");
    }
    Ok(format!("0x{}", raw.to_ascii_lowercase()))
}

/// Montant entier vers texte décimal, par exemple 1 000 500 avec 6 décimales donne `1.000500`.
pub fn format_units(value: U256, decimals: u32) -> String {
    let digits = value.to_string();
    let decimals = decimals as usize;
    if decimals == 0 {
        return digits;
    }
    let padded = format!("{digits:0>width$}", width = decimals + 1);
    let (int, frac) = padded.split_at(padded.len() - decimals);
    format!("{int}.{frac}")
}

pub fn pow10(exp: u32) -> U256 {
    U256::from(10u64).pow(U256::from(exp))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sujets_connus() {
        assert_eq!(
            topic(SIG_TRANSFER),
            "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef"
        );
        assert_eq!(
            topic(SIG_DEPOSIT),
            "0xdcbc1c05240f31ff3ad067ef1ee35ce4997762752e3a095284754544f4c709d7"
        );
    }

    #[test]
    fn selecteurs_connus() {
        assert_eq!(selector("totalSupply()"), "18160ddd");
        assert_eq!(selector("decimals()"), "313ce567");
        assert_eq!(selector("balanceOf(address)"), "70a08231");
    }

    #[test]
    fn adresse_depuis_un_mot() {
        let word = "0x000000000000000000000000ab5801a7d398351b8be11c439e05c5b3259aec9b";
        assert_eq!(
            word_to_address(word).unwrap(),
            "0xab5801a7d398351b8be11c439e05c5b3259aec9b"
        );
        assert!(word_to_address("0x1234").is_err());
    }

    #[test]
    fn mots_de_donnees() {
        let data = format!(
            "0x{}{}",
            encode_u256(U256::from(42u64)),
            encode_u256(U256::from(7u64))
        );
        let words = data_words(&data).unwrap();
        assert_eq!(words, vec![U256::from(42u64), U256::from(7u64)]);
        assert!(data_words("0x12").is_err());
    }

    #[test]
    fn mise_en_forme_des_montants() {
        assert_eq!(format_units(U256::from(1_000_500u64), 6), "1.000500");
        assert_eq!(format_units(U256::from(5u64), 6), "0.000005");
        assert_eq!(format_units(U256::zero(), 2), "0.00");
        assert_eq!(format_units(U256::from(12u64), 0), "12");
    }

    #[test]
    fn adresses_normalisees() {
        assert_eq!(
            normalize_address("0xAB5801a7D398351b8bE11C439e05C5B3259aeC9B").unwrap(),
            "0xab5801a7d398351b8be11c439e05c5b3259aec9b"
        );
        assert!(normalize_address("ab5801a7d398351b8be11c439e05c5b3259aec9b").is_err());
        assert!(normalize_address("0x123").is_err());
        assert!(normalize_address("0xzz5801a7d398351b8be11c439e05c5b3259aec9b").is_err());
    }

    #[test]
    fn quantites() {
        assert_eq!(parse_quantity("0x10").unwrap(), 16);
        assert!(parse_quantity("0xzz").is_err());
    }
}
