/**
 * Apparence claire ou sombre : celle du système par défaut, sauf choix
 * explicite. La clé n'a pas le préfixe `saas.` : ce réglage d'appareil survit
 * à la déconnexion et au changement d'établissement.
 */

export type Apparence = "systeme" | "clair" | "sombre";

export const CLE_APPARENCE = "apparence";

/** Exécuté dans `<head>` avant la première peinture, pour éviter un éclair. */
export const SCRIPT_APPARENCE = `try{var a=localStorage.getItem("${CLE_APPARENCE}");if(a==="clair"||a==="sombre")document.documentElement.dataset.theme=a}catch(e){}`;

export function lireApparence(): Apparence {
  if (typeof document === "undefined") return "systeme";
  const theme = document.documentElement.dataset.theme;
  return theme === "clair" || theme === "sombre" ? theme : "systeme";
}

export function choisirApparence(apparence: Apparence): void {
  if (apparence === "systeme") {
    delete document.documentElement.dataset.theme;
  } else {
    document.documentElement.dataset.theme = apparence;
  }
  try {
    if (apparence === "systeme") localStorage.removeItem(CLE_APPARENCE);
    else localStorage.setItem(CLE_APPARENCE, apparence);
  } catch {
    // Stockage indisponible : le choix vaut pour cette page seulement.
  }
}
