"use client";

import Erreur from "./error";
import "./globals.css";

/* Remplace la disposition racine quand elle échoue : porte donc `<html>`. */
export default function ErreurGlobale(props: {
  error: unknown;
  retry: () => void;
}) {
  return (
    <html lang="fr">
      <body>
        <Erreur {...props} />
      </body>
    </html>
  );
}
