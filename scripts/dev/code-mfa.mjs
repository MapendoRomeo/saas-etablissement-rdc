#!/usr/bin/env node
// Second facteur des comptes de démonstration (développement uniquement).
//
// L'API impose le MFA au propriétaire, au promoteur et au comptable d'un
// établissement, et aux comptes de plateforme. Ce script joue le rôle de
// l'application d'authentification :
// il enrôle le compte par les vrais endpoints, garde sa clé TOTP dans un dossier
// local ignoré par Git et donne le code du moment. Rien n'est contourné.
//
//   node scripts/dev/code-mfa.mjs admin@demo.rdc             code du moment
//   node scripts/dev/code-mfa.mjs --enroler admin@demo.rdc   premier enrôlement
//
// Variables : API_URL (défaut http://127.0.0.1:8081), DEMO_DOSSIER (défaut .),
// DEMO_ADMIN_PASSWORD_FILE (défaut <DEMO_DOSSIER>/.demo-admin-password).

import { createHmac } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const PAS_SECONDES = 30;
const ALPHABET = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

const dossier = () => process.env.DEMO_DOSSIER || ".";
const fichierCle = (email) => join(dossier(), `mfa-${email.replace(/[^a-z0-9.-]/gi, "_")}.txt`);

function decoderBase32(texte) {
  let bits = "";
  for (const caractere of texte.replace(/=+$/, "").toUpperCase()) {
    bits += ALPHABET.indexOf(caractere).toString(2).padStart(5, "0");
  }
  const octets = bits.match(/.{8}/g) ?? [];
  return Buffer.from(octets.map((o) => Number.parseInt(o, 2)));
}

/** Code TOTP (RFC 6238, SHA-1, 6 chiffres) d'une clé Base32. */
export function codeTotp(cle, instant = Date.now()) {
  const compteur = Buffer.alloc(8);
  compteur.writeBigUInt64BE(BigInt(Math.floor(instant / 1000 / PAS_SECONDES)));
  const hache = createHmac("sha1", decoderBase32(cle)).update(compteur).digest();
  const decalage = hache[hache.length - 1] & 0x0f;
  const valeur = hache.readUInt32BE(decalage) & 0x7fffffff;
  return String(valeur % 1_000_000).padStart(6, "0");
}

export function cleMfa(email) {
  const chemin = fichierCle(email);
  return existsSync(chemin) ? readFileSync(chemin, "utf8").trim() : null;
}

async function appeler(chemin, corps) {
  const base = process.env.API_URL || "http://127.0.0.1:8081";
  const reponse = await fetch(`${base}/api/v1/auth/${chemin}`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(corps),
  });
  const donnees = await reponse.json().catch(() => ({}));
  if (!reponse.ok) {
    throw new Error(`${chemin} : ${reponse.status} ${donnees.code ?? ""} ${donnees.message ?? ""}`);
  }
  return donnees;
}

async function enroler(email) {
  const fichierMdp = process.env.DEMO_ADMIN_PASSWORD_FILE || join(dossier(), ".demo-admin-password");
  const motDePasse = readFileSync(fichierMdp, "utf8").trim();
  const connexion = await appeler("login", { email, password: motDePasse });
  if (connexion.mfa_required) {
    if (cleMfa(email)) return "déjà enrôlé";
    throw new Error("MFA déjà actif, mais sa clé n'est pas dans le dossier local");
  }
  if (!connexion.mfa_enrollment_required) return "second facteur non exigé";
  const ticket = connexion.mfa_enrollment_ticket;
  const { manual_key: cle } = await appeler("mfa/enroll", { enrollment_ticket: ticket });
  // La clé est écrite avant la confirmation : un arrêt entre les deux ne doit
  // pas laisser un compte protégé par une clé perdue.
  writeFileSync(fichierCle(email), `${cle}\n`, { mode: 0o600 });
  await appeler("mfa/confirm", { enrollment_ticket: ticket, code: codeTotp(cle) });
  return "enrôlé";
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const enrolement = process.argv.includes("--enroler");
  const comptes = process.argv.slice(2).filter((a) => !a.startsWith("--"));
  if (comptes.length === 0) {
    console.error("Usage : node scripts/dev/code-mfa.mjs [--enroler] <e-mail>…");
    process.exit(2);
  }
  for (const email of comptes) {
    try {
      if (enrolement) {
        console.log(`${email} : ${await enroler(email)}`);
        continue;
      }
      const cle = cleMfa(email);
      if (!cle) throw new Error("aucune clé locale ; lancer d'abord --enroler");
      const reste = PAS_SECONDES - (Math.floor(Date.now() / 1000) % PAS_SECONDES);
      console.log(`${codeTotp(cle)}  (encore ${reste} s ; un code ne sert qu'une fois)`);
    } catch (erreur) {
      console.error(`${email} : ${erreur.message}`);
      process.exitCode = 1;
    }
  }
}
