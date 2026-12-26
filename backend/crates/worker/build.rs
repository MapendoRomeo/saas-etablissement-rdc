//! `sqlx::migrate!` embarque les migrations à la compilation : sans cette ligne,
//! cargo ne voit pas qu'un fichier a été ajouté et garde l'ancienne liste.
fn main() {
    println!("cargo:rerun-if-changed=../../migrations");
}
