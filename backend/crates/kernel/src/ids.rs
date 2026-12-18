//! Identifiants typés du domaine.
//!
//! Les UUIDv7 sont générés côté application (architecture § 8.1) : ils sont
//! triables dans le temps et n'exposent pas de séquence prévisible.

use std::fmt;
use std::str::FromStr;

use uuid::Uuid;

macro_rules! define_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            /// Génère un nouvel identifiant en UUIDv7.
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }

            /// Construit l'identifiant à partir d'un UUID existant (relecture, tests).
            pub const fn from_uuid(uuid: Uuid) -> Self {
                Self(uuid)
            }

            /// Retourne l'UUID sous-jacent.
            pub const fn as_uuid(&self) -> Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}", self.0)
            }
        }

        impl FromStr for $name {
            type Err = uuid::Error;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Ok(Self(Uuid::parse_str(s)?))
            }
        }
    };
}

define_id!(
    /// Identifiant d'un établissement (frontière d'isolation multi-tenant).
    TenantId
);

define_id!(
    /// Identifiant d'un compte utilisateur global (non rattaché à un tenant).
    UserId
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_nouvel_identifiant_est_un_uuid_v7() {
        let tenant = TenantId::new();
        assert_eq!(tenant.as_uuid().get_version_num(), 7);

        let user = UserId::new();
        assert_eq!(user.as_uuid().get_version_num(), 7);
    }

    #[test]
    fn un_identifiant_se_relit_en_texte() {
        let original = UserId::new();
        let parsed: UserId = original.to_string().parse().expect("UUID valide");
        assert_eq!(original, parsed);
    }

    #[test]
    fn un_identifiant_invalide_est_rejete() {
        assert!("pas-un-uuid".parse::<TenantId>().is_err());
    }
}
