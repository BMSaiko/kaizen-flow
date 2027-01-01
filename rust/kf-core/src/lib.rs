//! Núcleo partilhado do `kf`: o contrato de cada comando é argv, stdout, rc e ficheiros tocados.

pub mod agent_out;
pub mod attribution;
pub mod context_budget;
pub mod context_guard;
pub mod da_stop;
pub mod env_scrub;
pub mod parallel;
pub mod pending_handoff;
pub mod pytext;
pub mod rx;
pub mod secret_scan;
pub mod session;

/// Versão do pacote (igual a `package.json`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Saída de `kf version`: mesmo formato que `json.dumps` do Python (`{"version": "x"}`).
pub fn version_json() -> String {
    format!("{{\"version\": \"{VERSION}\"}}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_json_tem_o_formato_do_python() {
        assert_eq!(version_json(), format!("{{\"version\": \"{}\"}}", VERSION));
        assert!(version_json().starts_with("{\"version\": \""));
    }
}
