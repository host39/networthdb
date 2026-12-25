//! API configuration parsed from environment variables. See `docs/env.md`.

use std::path::PathBuf;

use jiff::tz::TimeZone;
use networthdb_core::{Environment, LogLevel};
use networthdb_database::{DbConfig, Env, EnvError, EnvParser};
use networthdb_middleware::origin;
use networthdb_security::AesSecretBox;
use rsauth::AuthConfig;

/// The key of `.env.sample`, which everyone can read.
const SAMPLE_SECRET_KEY: &str = "bmV0d29ydGhkYi1sb2NhbC1kZXZlbG9wbWVudC1rZXk=";

/// RSAuth's secrets in `.env.sample`, which everyone can read.
const SAMPLE_AUTH: [(&str, &str); 5] = [
    ("AUTH_SETUP_TOKEN", "local-setup-token-change-me"),
    (
        "AUTH_ENCRYPTION_KEY",
        "bmV0d29ydGhkYi1sb2NhbC1kZXZlbG9wbWVudC1rZXk",
    ),
    ("AUTH_OPAQUE_SETUP", SAMPLE_OPAQUE_SETUP),
    ("AUTH_OPAQUE_SETUP_PREVIOUS", SAMPLE_OPAQUE_SETUP),
    (
        "AUTH_MFA_KEY",
        "bmV0d29ydGhkYi1sb2NhbC1zZWNvbmQtZmFjdG9ycyE",
    ),
];
const SAMPLE_OPAQUE_SETUP: &str = "opaque-v1:WSw6lCyyEEoHyikgt6hWSW033-5axKpy4QWJ1qzT1a5bCf5kzdEXv0u7a6vjDeCTLe49zMWiX5eRwSX0gw7ttvORLrbRslVGBMpL4pa36zFGaCeT5N3KEMiE0BZQCtMB_kVfN2y4Cv2Y__Bh7NAEhfM30T20zxf4f4xF8OODS1w";

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub environment: Environment,
    pub host: String,
    pub port: u16,
    pub log_level: LogLevel,
    pub program_time_zone: TimeZone,
    /// rsauth's `AUTH_*` variables.
    pub auth: AuthConfig,
    /// Seals account numbers, passwords and statement files (`SECRET_KEY`).
    pub secrets: AesSecretBox,
    /// The folder with the Thunderbird profiles that people here may read (`THUNDERBIRD_DIR`).
    pub thunderbird: Option<PathBuf>,
    pub auto_migrate: bool,
    /// Exact origins browsers may call the API from, besides localhost in `local`.
    pub cors_allowed_origins: Vec<String>,
    pub db: DbConfig,
}

impl AppConfig {
    pub fn parse(env: &Env) -> Result<Self, EnvError> {
        let mut parser = EnvParser::new(env);
        let environment = parser.parse::<Environment>("ENVIRONMENT");
        let host = parser
            .optional("HOST")
            .unwrap_or_else(|| "127.0.0.1".to_owned());
        let port = parser.parse_or::<u16>("PORT", 3000);
        let log_level = parser.parse_or("LOG_LEVEL", LogLevel::Info);
        let program_time_zone = match parser.optional("PROGRAM_TIME_ZONE") {
            Some(zone) => TimeZone::get(&zone).unwrap_or_else(|_| {
                parser.reject("PROGRAM_TIME_ZONE");
                TimeZone::UTC
            }),
            None => TimeZone::UTC,
        };
        let auto_migrate = parser.parse_or("AUTO_MIGRATE", true);
        let cors_entries = parser
            .optional("CORS_ALLOWED_ORIGINS")
            .map(|value| comma_list(&value))
            .unwrap_or_default();
        let cors_allowed_origins: Vec<String> = cors_entries
            .iter()
            .filter_map(|entry| origin(entry))
            .collect();

        if port == 0 {
            parser.reject("PORT");
        }
        // One bad entry refuses the whole list, so a typo never narrows or widens it unnoticed.
        if cors_allowed_origins.len() != cors_entries.len() {
            parser.reject("CORS_ALLOWED_ORIGINS");
        }
        let secret_key = parser.required("SECRET_KEY");
        let secrets = AesSecretBox::parse(&secret_key);
        if secrets.is_err() || (secret_key == SAMPLE_SECRET_KEY && !environment.is_local()) {
            parser.reject("SECRET_KEY");
        }
        // What authenticator apps and browsers call this app, unless the operator names it. RSAuth
        // refuses the name of what is off.
        let mut auth_vars = env.vars().clone();
        for (switch, name) in [
            ("AUTH_MFA", "AUTH_MFA_ISSUER"),
            ("AUTH_MFA_WEBAUTHN", "AUTH_WEBAUTHN_RP_NAME"),
        ] {
            if auth_vars.get(switch).is_some_and(|value| value == "true") {
                auth_vars
                    .entry(name.to_owned())
                    .or_insert_with(|| "NetworthDB".to_owned());
            }
        }
        // Each person decides for their own account. Without the vault, the server could not tell
        // who is encrypted and would take their plaintext.
        let vault = auth_vars.insert("AUTH_VAULT".to_owned(), "true".to_owned());
        if vault.is_some_and(|value| value != "true") {
            parser.reject("AUTH_VAULT");
        }
        let auth = AuthConfig::parse(&auth_vars);
        if let Err(error) = &auth {
            for field in &error.fields {
                parser.reject(*field);
            }
            for ignored in &error.ignored {
                let hint = match &ignored.closest {
                    Some(closest) => format!("unknown, did you mean {closest}?"),
                    None => "nothing enabled uses it".to_owned(),
                };
                parser.reject(format!("{} ({hint})", ignored.name));
            }
        }
        let thunderbird = parser.optional("THUNDERBIRD_DIR").map(PathBuf::from);
        // A typo shows at startup, not as profiles that nobody finds.
        if thunderbird.as_ref().is_some_and(|folder| !folder.is_dir()) {
            parser.reject("THUNDERBIRD_DIR");
        }
        if !environment.is_local() {
            for (name, sample) in SAMPLE_AUTH {
                // RSAuth also reads padded base64url.
                let value = parser.optional(name).unwrap_or_default();
                if value.trim_end_matches('=') == sample {
                    parser.reject(name);
                }
            }
        }
        parser.finish("api.config.env.invalid")?;
        let (Ok(secrets), Ok(auth)) = (secrets, auth) else {
            unreachable!("finish fails when a field was rejected");
        };

        Ok(Self {
            environment,
            host,
            port,
            log_level,
            program_time_zone,
            auth,
            secrets,
            thunderbird,
            auto_migrate,
            cors_allowed_origins,
            db: DbConfig::parse(env)?,
        })
    }
}

fn comma_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use rsauth::testing::Fakes;

    use super::*;

    const REQUIRED: [(&str, &str); 8] = [
        ("DB_HOST", "localhost"),
        ("DB_PORT", "5432"),
        ("DB_NAME", "networthdb"),
        ("DB_USER", "postgres"),
        ("DB_PASSWORD", "postgres"),
        ("SECRET_KEY", "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="),
        ("AUTH_OPAQUE_SETUP", Fakes::SETUP),
        ("AUTH_PUBLIC_URL", "https://money.example.com"),
    ];

    fn env(extra: &[(&str, &str)]) -> Env {
        REQUIRED
            .iter()
            .chain(extra)
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn refuses_the_sample_auth_secrets_outside_local() {
        let sample = include_str!("../../.env.sample");
        for (name, value) in SAMPLE_AUTH {
            let mut extra = vec![(name, value)];
            if name == "AUTH_MFA_KEY" {
                extra.push(("AUTH_MFA", "true"));
            }
            let parse = |environment| {
                let extra = [&extra[..], &[("ENVIRONMENT", environment)]].concat();
                AppConfig::parse(&env(&extra))
            };
            assert!(parse("local").is_ok(), "{name}");
            assert_eq!(parse("production").expect_err("refused").fields, [name]);
            assert!(sample.contains(&format!("{}={value}\n", name.trim_end_matches("_PREVIOUS"))));
        }
    }

    #[test]
    fn names_settings_without_effect() {
        let error = AppConfig::parse(&env(&[
            ("ENVIRONMENT", "local"),
            ("AUTH_MFA_ISSUER", "Money"),
            ("AUTH_REGISTRATON", "open"),
        ]));
        let error = error.expect_err("refused").to_string();
        assert!(error.contains("AUTH_MFA_ISSUER (nothing enabled uses it)"));
        assert!(error.contains("AUTH_REGISTRATON (unknown, did you mean AUTH_REGISTRATION?)"));
    }

    #[test]
    fn applies_defaults() {
        let config = AppConfig::parse(&env(&[("ENVIRONMENT", "local")])).expect("valid");
        assert_eq!(config.host, "127.0.0.1");
        assert_eq!(config.port, 3000);
        assert_eq!(config.log_level, LogLevel::Info);
        assert!(config.auto_migrate);
        assert!(config.cors_allowed_origins.is_empty());
    }

    #[test]
    fn validates_the_programs_time_zone() {
        let parse = |zone| {
            AppConfig::parse(&env(&[
                ("ENVIRONMENT", "local"),
                ("PROGRAM_TIME_ZONE", zone),
            ]))
        };
        let config = parse("Asia/Kolkata").expect("IANA zone");
        assert_eq!(config.program_time_zone.iana_name(), Some("Asia/Kolkata"));
        assert_eq!(
            parse("Not/AZone").expect_err("invalid zone").fields,
            ["PROGRAM_TIME_ZONE"]
        );
    }

    #[test]
    fn parses_auto_migrate() {
        let parse = |value| {
            AppConfig::parse(&env(&[
                ("ENVIRONMENT", "production"),
                ("AUTO_MIGRATE", value),
            ]))
        };
        assert!(parse("true").expect("enabled").auto_migrate);
        assert!(!parse("false").expect("manual mode").auto_migrate);
        assert_eq!(
            parse("never").expect_err("invalid").fields,
            ["AUTO_MIGRATE"]
        );
    }

    #[test]
    fn refuses_the_sample_key_outside_local() {
        let parse = |environment| {
            AppConfig::parse(&env(&[
                ("ENVIRONMENT", environment),
                ("SECRET_KEY", SAMPLE_SECRET_KEY),
            ]))
        };
        assert!(parse("local").is_ok());
        for environment in ["development", "staging", "production"] {
            let error = parse(environment).expect_err("refused");
            assert_eq!(error.key, "api.config.env.invalid");
            assert_eq!(error.fields, ["SECRET_KEY"], "{environment}");
        }
    }

    #[test]
    fn the_sample_key_is_the_one_in_the_sample() {
        let sample = include_str!("../../.env.sample");
        assert!(sample.contains(&format!("SECRET_KEY={SAMPLE_SECRET_KEY}\n")));
    }

    #[test]
    fn encryption_cannot_be_turned_off() {
        let env = env(&[("ENVIRONMENT", "local"), ("AUTH_VAULT", "false")]);
        assert_eq!(
            AppConfig::parse(&env).expect_err("invalid").fields,
            ["AUTH_VAULT"]
        );
    }

    #[test]
    fn reports_invalid_auth_variables_with_the_others() {
        let error = AppConfig::parse(&env(&[
            ("ENVIRONMENT", "local"),
            ("PORT", "0"),
            ("SECRET_KEY", "short"),
            ("AUTH_REGISTRATION", "maybe"),
        ]))
        .expect_err("invalid");
        assert_eq!(error.fields, ["PORT", "SECRET_KEY", "AUTH_REGISTRATION"]);
    }

    #[test]
    fn reports_invalid_values() {
        let error = AppConfig::parse(&env(&[
            ("ENVIRONMENT", "qa"),
            ("PORT", "http"),
            ("LOG_LEVEL", "loud"),
        ]))
        .expect_err("invalid");
        assert_eq!(error.fields, vec!["ENVIRONMENT", "PORT", "LOG_LEVEL"]);
    }

    #[test]
    fn wants_an_existing_thunderbird_folder() {
        let parse = |folder| {
            AppConfig::parse(&env(&[
                ("ENVIRONMENT", "local"),
                ("THUNDERBIRD_DIR", folder),
            ]))
        };
        assert_eq!(
            parse("/").expect("valid").thunderbird,
            Some(PathBuf::from("/"))
        );
        let error = parse("/does/not/exist").expect_err("refused");
        assert_eq!(error.fields, ["THUNDERBIRD_DIR"]);
    }

    #[test]
    fn splits_cors_origins() {
        let config = AppConfig::parse(&env(&[
            ("ENVIRONMENT", "local"),
            (
                "CORS_ALLOWED_ORIGINS",
                "https://app.example.com, tauri://localhost,",
            ),
        ]))
        .expect("valid");
        assert_eq!(
            config.cors_allowed_origins,
            vec!["https://app.example.com", "tauri://localhost"]
        );
    }

    #[test]
    fn refuses_cors_entries_that_are_not_origins() {
        let error = AppConfig::parse(&env(&[
            ("ENVIRONMENT", "local"),
            (
                "CORS_ALLOWED_ORIGINS",
                "https://app.example.com,.example.org",
            ),
        ]))
        .expect_err("refused");
        assert_eq!(error.fields, vec!["CORS_ALLOWED_ORIGINS"]);
    }
}
