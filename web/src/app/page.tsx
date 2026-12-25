import { redirect } from "next/navigation";

/* La racine n'a pas d'écran propre. `/espace` vérifie la session et renvoie à
 * la connexion si elle manque : le cookie de prolongation, limité à `/api`,
 * n'est pas lisible ici, donc l'absence d'accès ne prouve pas la déconnexion. */
export default function Racine() {
  redirect("/espace");
}
