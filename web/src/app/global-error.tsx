"use client";

import type { CSSProperties } from "react";
import Erreur from "./error";
import "./globals.css";

/* `--police` vient de la disposition racine. Sans valeur, `--font-sans` serait
 * invalide et la page tomberait sur la police à empattements du navigateur. */
const POLICE_DE_SECOURS = { "--police": "system-ui" } as CSSProperties;

/* Remplace la disposition racine quand elle échoue : porte donc `<html>`. */
export default function ErreurGlobale(props: {
  error: unknown;
  retry: () => void;
}) {
  return (
    <html lang="fr" style={POLICE_DE_SECOURS}>
      <body>
        <Erreur {...props} />
      </body>
    </html>
  );
}
