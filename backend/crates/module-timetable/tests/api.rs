//! Salles, créneaux et emploi du temps (E-09) sur PostgreSQL réel.
//!
//! `DATABASE_URL=… cargo test -p module-timetable -- --include-ignored`

#[path = "api/outils.rs"]
mod outils;

#[path = "api/cadre.rs"]
mod cadre;
#[path = "api/consultation.rs"]
mod consultation;
#[path = "api/elaboration.rs"]
mod elaboration;
#[path = "api/heures.rs"]
mod heures;
#[path = "api/mesure.rs"]
mod mesure;
#[path = "api/periodes.rs"]
mod periodes;
#[path = "api/publication.rs"]
mod publication;
