//! Contas de usuário, perfis e ranking de vitórias.
//! Mantido fora do `game-core` (camada de produto/serviço no servidor).

use crate::crypto::{hash_password, random_token, verify_password};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub username: String,
    pub password_hash: String,
    pub matches_played: u32,
    pub wins: u32,
    pub losses: u32,
    pub rating: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicProfile {
    pub username: String,
    pub matches_played: u32,
    pub wins: u32,
    pub losses: u32,
    pub rating: i32,
}

impl From<&Account> for PublicProfile {
    fn from(a: &Account) -> Self {
        Self {
            username: a.username.clone(),
            matches_played: a.matches_played,
            wins: a.wins,
            losses: a.losses,
            rating: a.rating,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthResponse {
    pub token: String,
    pub profile: PublicProfile,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedAccounts {
    accounts: BTreeMap<String, Account>,
    sessions: BTreeMap<String, String>,
}

pub struct AccountStore {
    inner: Mutex<PersistedAccounts>,
}

impl AccountStore {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(PersistedAccounts::default()),
        }
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        let data: PersistedAccounts =
            serde_json::from_str(json).map_err(|e| format!("contas inválidas: {e}"))?;
        Ok(Self {
            inner: Mutex::new(data),
        })
    }

    pub fn to_json(&self) -> Result<String, String> {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        serde_json::to_string(&*g).map_err(|e| format!("serializar contas: {e}"))
    }

    fn normalize_username(raw: &str) -> Result<String, String> {
        let u = raw.trim().to_lowercase();
        if u.len() < 3 || u.len() > 24 {
            return Err("Usuário deve ter entre 3 e 24 caracteres".into());
        }
        if !u
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err("Usuário aceita apenas letras, números, '_' e '-'".into());
        }
        Ok(u)
    }

    fn cap_user_sessions(sessions: &mut BTreeMap<String, String>, user: &str, max_per_user: usize) {
        let user_tokens: Vec<String> = sessions
            .iter()
            .filter(|(_, u)| u.as_str() == user)
            .map(|(tok, _)| tok.clone())
            .collect();
        if user_tokens.len() >= max_per_user {
            let excess = user_tokens.len() - max_per_user + 1;
            for old in user_tokens.into_iter().take(excess) {
                sessions.remove(&old);
            }
        }
    }

    pub fn register(&self, username: &str, password: &str) -> Result<AuthResponse, String> {
        let user = Self::normalize_username(username)?;
        if password.len() < 6 || password.len() > 128 {
            return Err("Senha deve ter entre 6 e 128 caracteres".into());
        }
        // Verifica existência antes do hash caro (sem segurar Mutex durante PBKDF2!).
        {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.accounts.contains_key(&user) {
                return Err("Usuário já cadastrado".into());
            }
        }
        let password_hash = hash_password(password);

        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.accounts.contains_key(&user) {
            return Err("Usuário já cadastrado".into());
        }
        let account = Account {
            username: user.clone(),
            password_hash,
            matches_played: 0,
            wins: 0,
            losses: 0,
            rating: 1000,
        };
        let profile = PublicProfile::from(&account);
        g.accounts.insert(user.clone(), account);
        let token = random_token();
        g.sessions.insert(token.clone(), user);
        Ok(AuthResponse { token, profile })
    }

    pub fn login(&self, username: &str, password: &str) -> Result<AuthResponse, String> {
        let user = Self::normalize_username(username)?;
        // Lê hash sob lock e solta o Mutex ANTES de rodar PBKDF2.
        let (stored_hash, profile) = {
            let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let acc = g
                .accounts
                .get(&user)
                .ok_or_else(|| "Usuário ou senha inválidos".to_string())?;
            (acc.password_hash.clone(), PublicProfile::from(acc))
        };
        if !verify_password(password, &stored_hash) {
            return Err("Usuário ou senha inválidos".into());
        }
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::cap_user_sessions(&mut g.sessions, &user, 8);
        let token = random_token();
        g.sessions.insert(token.clone(), user);
        Ok(AuthResponse { token, profile })
    }

    pub fn logout(&self, token: &str) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .sessions
            .remove(token)
            .is_some()
    }

    pub fn authenticate(&self, token: &str) -> Option<PublicProfile> {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let user = g.sessions.get(token)?;
        g.accounts.get(user).map(PublicProfile::from)
    }

    pub fn profile(&self, username: &str) -> Option<PublicProfile> {
        let user = username.trim().to_lowercase();
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.accounts.get(&user).map(PublicProfile::from)
    }

    pub fn ranking(&self, limit: usize) -> Vec<PublicProfile> {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut list: Vec<PublicProfile> = g.accounts.values().map(PublicProfile::from).collect();
        list.sort_by(|a, b| {
            b.rating
                .cmp(&a.rating)
                .then_with(|| b.wins.cmp(&a.wins))
                .then_with(|| a.username.cmp(&b.username))
        });
        list.truncate(limit);
        list
    }

    pub fn count(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .accounts
            .len()
    }

    pub fn record_match_result(&self, winner: Option<&str>, losers: &[String]) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(w) = winner {
            if let Some(acc) = g.accounts.get_mut(w) {
                acc.matches_played += 1;
                acc.wins += 1;
                acc.rating += 25;
            }
        }
        for l in losers {
            if Some(l.as_str()) == winner {
                continue;
            }
            if let Some(acc) = g.accounts.get_mut(l) {
                acc.matches_played += 1;
                acc.losses += 1;
                acc.rating = (acc.rating - 15).max(100);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cadastro_login_e_ranking() {
        let store = AccountStore::new();
        let a = store.register("Gen_Silva", "senha123").unwrap();
        assert_eq!(a.profile.username, "gen_silva");
        assert!(store.register("gen_silva", "outra123").is_err());

        let b = store.register("cmd_costa", "segredo99").unwrap();
        assert!(store.login("cmd_costa", "errada").is_err());
        let logged = store.login("cmd_costa", "segredo99").unwrap();
        assert_eq!(
            store.authenticate(&logged.token).unwrap().username,
            "cmd_costa"
        );

        store.record_match_result(Some("gen_silva"), std::slice::from_ref(&b.profile.username));
        let rank = store.ranking(10);
        assert_eq!(rank[0].username, "gen_silva");
        assert_eq!(rank[0].wins, 1);
        assert_eq!(rank[0].rating, 1025);
        assert_eq!(rank[1].username, "cmd_costa");
        assert_eq!(rank[1].losses, 1);
        assert_eq!(rank[1].rating, 985);
    }
}
