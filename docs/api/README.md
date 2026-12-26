# Documentation de l'API

**Tout régénérer, en une commande** (PostgreSQL démarré, `DATABASE_URL` défini, une dizaine de minutes) :

```bash
node scripts/api/openapi.mjs --tests
```

`openapi.json` décrit toutes les routes `/api/v1` en OpenAPI 3.1. Il s'ouvre dans Swagger UI, Redoc, Postman ou un générateur de clients. On ne le modifie jamais à la main.

## Quand régénérer

| Ce qui change | Commande |
|---|---|
| La réponse d'une route, ou une route nouvelle | `node scripts/api/openapi.mjs --tests` : rejoue tous les tests et note la forme de chaque réponse |
| Un droit, un paramètre, un champ de corps, un commentaire `///`, une ligne de contrats-modules.md | `node scripts/api/openapi.mjs` : quelques secondes, sans test ; les réponses connues restent |
| Un seul module, pour aller vite | `node scripts/api/openapi.mjs --tests --ajouter -- cargo test -p module-cash -- --include-ignored` : complète les réponses connues, sans retirer un champ disparu |

Relire ensuite les différences du fichier : ce sont celles du contrat. Une autre commande de test se donne après `--` ; elle reçoit `OPENAPI_RELEVE`, le dossier où les tests écrivent.

## Lire

| Élément | Où |
|---|---|
| Conventions communes (dates, montants, pagination, erreurs, idempotence) | `info.description`, reprise de [contrats-modules.md](../architecture/contrats-modules.md) § 2 |
| Droit exigé | `x-permission` : une seule de ces permissions suffit ; `x-permission-selon-le-cas` : exigée en plus dans certains cas |
| Contrôles | `x-controles` : `session` (toute session), `membre` (tout membre de l'école), `partout` (rôle valable pour toute l'école), `perimetre`, `confirmation` (`X-Step-Up-Token`) |
| Description | Commentaire `///` de la fonction qui répond, à défaut la ligne de contrats-modules.md qui cite la route |
| Corps attendus | `components.schemas`, nommés d'après le code : `cash.encaissement.SaisiePaiement` |
| Réponses | Champs, types et valeurs nulles vus pendant les tests. Une structure rendue par plusieurs routes n'a qu'un schéma, nommé d'après l'une d'elles : `finance.invoices.id` |
| Contenu inconnu | `x-non-observe` : une liste restée vide ou un champ resté nul dans tous les tests |

## Ce qui est garanti

- La CI compare le fichier au code (`node scripts/api/openapi.mjs --verifier`) : une route, un droit, un paramètre ou un champ de corps qui diffère fait échouer la vérification, et le message le nomme.
- Pendant `cargo test`, chaque réponse est comparée au fichier. Un champ, un type ou un statut de succès qui n'y est pas fait échouer le test, avec la route et le champ.
- Un relevé ne contient que des noms de champs, des types et des codes d'erreur : jamais une valeur.

## Ce qui ne l'est pas

- Un champ de corps est dit obligatoire quand le serveur ne peut pas lire la demande sans lui. Les règles métier ajoutent des exigences : elles répondent `422` avec le champ en cause.
- Un champ de réponse est dit obligatoire, ou jamais nul, parce que tous les tests l'ont montré ainsi. Un module peut ajouter des champs : un client ignore ceux qu'il ne connaît pas.
- Les codes d'erreur cités sont ceux que les tests ont provoqués ; d'autres sont possibles, dans la même enveloppe.

## État

<!-- GENERE : debut (scripts/api/openapi.mjs) -->

513 routes ; 512 ont au moins une réponse de succès observée. 208 champs ou listes n'ont montré aucun contenu (`x-non-observe`).

Routes sans réponse de succès observée (1) :

- `PUT /api/v1/staff/assignments/homeroom/{id}`

<!-- GENERE : fin -->
