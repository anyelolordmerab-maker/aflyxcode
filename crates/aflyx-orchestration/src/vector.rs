//! Vectores para memoria híbrida: embedding determinista de respaldo, códec
//! little-endian acotado, similitud coseno y fusión ponderada configurable.

use serde::{Deserialize, Serialize};

pub const FALLBACK_MODEL: &str = "hash-v1";
pub const FALLBACK_DIM: usize = 64;
pub const MAX_DIM: usize = 4096;

/// Peso relativo de la parte semántica y léxica. Se normalizan al fusionar.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HybridWeights {
    pub semantic: f32,
    pub lexical: f32,
}

impl Default for HybridWeights {
    fn default() -> Self {
        Self {
            semantic: 0.65,
            lexical: 0.35,
        }
    }
}

impl HybridWeights {
    pub fn validate(&self) -> Result<(), String> {
        if !self.semantic.is_finite()
            || !self.lexical.is_finite()
            || self.semantic < 0.0
            || self.lexical < 0.0
            || (self.semantic == 0.0 && self.lexical == 0.0)
        {
            return Err("hybrid weights must be finite, non-negative and not both zero".into());
        }
        Ok(())
    }

    pub fn normalized(&self) -> Result<(f32, f32), String> {
        self.validate()?;
        let total = self.semantic + self.lexical;
        Ok((self.semantic / total, self.lexical / total))
    }
}

/// Embedding local determinista (hashing trick multilingüe sobre palabras y
/// bigramas de caracteres). No usa red ni aleatoriedad: mismo texto -> vector.
pub fn fallback_embedding(text: &str) -> Vec<f32> {
    let mut vector = vec![0.0f32; FALLBACK_DIM];
    let lower = text.to_lowercase();
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in lower.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            current.push(ch);
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    let mut add = |feature: &str, weight: f32| {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in feature.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
        let index = (hash as usize) % FALLBACK_DIM;
        let sign = if (hash >> 63) == 0 { 1.0 } else { -1.0 };
        vector[index] += sign * weight;
    };
    for token in &tokens {
        add(&format!("w:{token}"), 1.0);
        let chars: Vec<char> = token.chars().collect();
        if chars.len() > 1 {
            for pair in chars.windows(2).take(64) {
                add(&format!("b:{}{}", pair[0], pair[1]), 0.35);
            }
        }
    }
    normalize(&mut vector);
    vector
}

fn normalize(vector: &mut [f32]) {
    let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm > 0.0 {
        for value in vector.iter_mut() {
            *value /= norm;
        }
    }
}

pub fn cosine(left: &[f32], right: &[f32]) -> f32 {
    if left.is_empty() || left.len() != right.len() || left.len() > MAX_DIM {
        return 0.0;
    }
    let mut dot = 0.0f32;
    let mut left_norm = 0.0f32;
    let mut right_norm = 0.0f32;
    for (a, b) in left.iter().zip(right) {
        if !a.is_finite() || !b.is_finite() {
            return 0.0;
        }
        dot += a * b;
        left_norm += a * a;
        right_norm += b * b;
    }
    let denominator = left_norm.sqrt() * right_norm.sqrt();
    if denominator <= f32::EPSILON {
        0.0
    } else {
        (dot / denominator).clamp(-1.0, 1.0)
    }
}

/// Valida y normaliza (L2) un vector de embedding externo o local.
pub fn validate_vector(vector: &[f32]) -> Result<Vec<f32>, String> {
    if vector.is_empty() || vector.len() > MAX_DIM {
        return Err(format!("embedding dimension must be 1..={MAX_DIM}"));
    }
    if vector.iter().any(|value| !value.is_finite()) {
        return Err("embedding values must be finite".into());
    }
    let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm <= f32::EPSILON {
        return Err("embedding cannot be the zero vector".into());
    }
    Ok(vector.iter().map(|value| value / norm).collect())
}

pub fn encode_vector(vector: &[f32]) -> Result<Vec<u8>, String> {
    if vector.is_empty() || vector.len() > MAX_DIM {
        return Err(format!("embedding dimension must be 1..={MAX_DIM}"));
    }
    if vector.iter().any(|value| !value.is_finite()) {
        return Err("embedding values must be finite".into());
    }
    let mut bytes = Vec::with_capacity(vector.len() * 4);
    for value in vector {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    Ok(bytes)
}

pub fn decode_vector(bytes: &[u8]) -> Result<Vec<f32>, String> {
    if bytes.is_empty() || bytes.len() % 4 != 0 || bytes.len() / 4 > MAX_DIM {
        return Err("stored embedding has an invalid length".into());
    }
    let mut vector = Vec::with_capacity(bytes.len() / 4);
    for chunk in bytes.chunks_exact(4) {
        let value = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        if !value.is_finite() {
            return Err("stored embedding contains non-finite values".into());
        }
        vector.push(value);
    }
    Ok(vector)
}

/// Fusión ponderada de scores ya normalizados a `[0, 1]`.
pub fn fuse(
    lexical_score: f32,
    semantic_score: f32,
    weights: HybridWeights,
) -> Result<f32, String> {
    let (semantic_weight, lexical_weight) = weights.normalized()?;
    let lexical = if lexical_score.is_finite() {
        lexical_score.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let semantic = if semantic_score.is_finite() {
        semantic_score.clamp(0.0, 1.0)
    } else {
        0.0
    };
    Ok(semantic * semantic_weight + lexical * lexical_weight)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_embedding_is_deterministic_and_similarity_tracks_content() {
        let a = fallback_embedding("deploy del backend en rust con axum");
        let b = fallback_embedding("deploy del backend en rust con axum");
        let c = fallback_embedding("receta de cocina con tomate y albahaca");
        assert_eq!(a, b);
        assert_eq!(a.len(), FALLBACK_DIM);
        assert!((cosine(&a, &a) - 1.0).abs() < 1e-5);
        assert!(cosine(&a, &a) > cosine(&a, &c));
        assert_eq!(cosine(&a, &[]), 0.0);
        assert!((fallback_embedding("único ñandú").len() as f32) > 0.0);
    }

    #[test]
    fn codec_and_weights_validate_bounds() {
        let vector = vec![0.5, -0.5, 0.25];
        let bytes = encode_vector(&vector).unwrap();
        let decoded = decode_vector(&bytes).unwrap();
        assert_eq!(decoded.len(), 3);
        assert!(decode_vector(&[1, 2, 3]).is_err());
        assert!(decode_vector(&vec![0u8; (MAX_DIM + 1) * 4]).is_err());
        assert!(encode_vector(&[f32::NAN]).is_err());
        assert!(validate_vector(&[0.0, 0.0]).is_err());
        let normalized = validate_vector(&[3.0, 4.0]).unwrap();
        assert!((normalized[0] - 0.6).abs() < 1e-6);

        let weights = HybridWeights {
            semantic: 3.0,
            lexical: 1.0,
        };
        let (semantic, lexical) = weights.normalized().unwrap();
        assert!((semantic - 0.75).abs() < 1e-6);
        assert!((lexical - 0.25).abs() < 1e-6);
        assert!((fuse(0.4, 0.8, weights).unwrap() - 0.7).abs() < 1e-6);
        assert!(
            HybridWeights {
                semantic: 0.0,
                lexical: 0.0
            }
            .validate()
            .is_err()
        );
        assert!(
            HybridWeights {
                semantic: f32::NAN,
                lexical: 1.0
            }
            .validate()
            .is_err()
        );
    }
}
