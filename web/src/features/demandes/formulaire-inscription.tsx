"use client";

import * as React from "react";
import Link from "next/link";
import { ArrowLeft, ChevronDown } from "lucide-react";
import { FormErrorSummary } from "@/components/patterns/form-error-summary";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { CLASSES_CONTOUR_CHAMP } from "@/components/ui/champ-classes";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import {
  BoutonEtape,
  CLASSES_BOUTON,
  CLASSES_CHAMP,
} from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { Issue } from "@/features/auth/issue";
import { LienConnexion } from "@/features/auth/lien-connexion";
import {
  CONSERVATION_JOURS,
  erreursParChamp,
  NIVEAUX,
  PROVINCES,
  ROUTE_DEPOT,
  TAILLE_MESSAGE,
} from "@/features/demandes/donnees";
import { EchecEnvoi, echecDe, type Echec } from "@/features/demandes/echec-envoi";
import { appelApi, nouvelIdentifiant } from "@/lib/api/client";
import { validateEmail } from "@/lib/email";
import { cn } from "@/lib/utils";

/**
 * Une école demande son inscription, sans compte (FR-SAAS-001, UX-PLT-01) : trois
 * courts groupes de questions. Chaque étape a son entrée dans l'historique, pour que le
 * retour du téléphone mène à la précédente au lieu de tout perdre. Elle ne vient pas de
 * `useSearchParams`, qui priverait la première de son HTML sur un réseau lent. La saisie
 * reste en mémoire et n'est écrite nulle part sur l'appareil.
 */

const ROUTE_SUIVI = "/inscription-ecole/suivi";
const CLASSES_LIEN =
  "inline-flex min-h-11 items-center gap-2 font-semibold text-action underline-offset-4 hover:underline";

type Saisie = {
  school_name: string;
  levels: string[];
  student_estimate: string;
  province: string;
  city: string;
  address: string;
  contact_name: string;
  contact_role: string;
  contact_email: string;
  contact_phone: string;
  message: string;
  consent: boolean;
};
type Champ = keyof Saisie;
type ChampTexte = Exclude<Champ, "levels" | "message" | "consent">;

const VIDE: Saisie = {
  school_name: "",
  levels: [],
  student_estimate: "",
  province: "",
  city: "",
  address: "",
  contact_name: "",
  contact_role: "",
  contact_email: "",
  contact_phone: "",
  message: "",
  consent: false,
};

const LIBELLES: Record<Champ, string> = {
  school_name: "Nom de l'école",
  levels: "Niveaux enseignés",
  student_estimate: "Nombre d'élèves",
  province: "Province",
  city: "Ville ou territoire",
  address: "Adresse",
  contact_name: "Votre nom complet",
  contact_role: "Votre fonction",
  contact_email: "Votre adresse e-mail",
  contact_phone: "Votre téléphone",
  message: "Un mot à ajouter\u00a0?",
  consent: "Votre accord",
};

const ETAPES: readonly {
  titre: string;
  precision: string;
  champs: readonly Champ[];
}[] = [
  {
    titre: "Votre école",
    precision: "Dites-nous qui elle est.",
    champs: ["school_name", "levels", "student_estimate"],
  },
  {
    titre: "Son adresse",
    precision: "Où se trouve-t-elle\u00a0?",
    champs: ["province", "city", "address"],
  },
  {
    titre: "Et vous\u00a0?",
    precision: "C'est à vous que nous répondrons.",
    champs: [
      "contact_name",
      "contact_role",
      "contact_email",
      "contact_phone",
      "message",
      "consent",
    ],
  },
];

const effectif = (texte: string) => Number(texte.replace(/\s/g, ""));

/** Mêmes règles que l'API, qui reste seule juge ; `null` si le champ est bon. */
function defautDe(champ: Champ, saisie: Saisie): string | null {
  const tropCourt = (min: number, message: string) =>
    String(saisie[champ]).trim().length < min ? message : null;
  switch (champ) {
    case "school_name":
      return tropCourt(2, "Indiquez le nom de l'école.");
    case "levels":
      return saisie.levels.length === 0 ? "Choisissez au moins un niveau." : null;
    case "student_estimate": {
      const nombre = effectif(saisie.student_estimate);
      return Number.isInteger(nombre) && nombre >= 1 && nombre <= 50_000
        ? null
        : "Indiquez un nombre d'élèves, même approximatif.";
    }
    case "province":
      return saisie.province === "" ? "Choisissez la province." : null;
    case "city":
      return tropCourt(2, "Indiquez la ville ou le territoire.");
    case "address":
      return tropCourt(5, "Indiquez l'adresse.");
    case "contact_name":
      return tropCourt(2, "Indiquez votre nom complet.");
    case "contact_role":
      return tropCourt(2, "Indiquez votre fonction dans l'école.");
    case "contact_email":
      return validateEmail(saisie.contact_email);
    case "contact_phone": {
      // Un carnet d'adresses entoure de signes invisibles les numéros qu'on y copie.
      const telephone = saisie.contact_phone.replace(/\p{Cf}/gu, "");
      const chiffres = telephone.replace(/\D/g, "").length;
      return /^[\d\s+\-./()]*$/.test(telephone) &&
        chiffres >= 9 &&
        chiffres <= 15
        ? null
        : "Numéro invalide. Exemple : 0812 345 678 ou +243 812 345 678.";
    }
    case "message":
      return null;
    case "consent":
      return saisie.consent
        ? null
        : "Votre accord est nécessaire pour étudier la demande.";
  }
}

type Erreurs = Partial<Record<Champ, string>>;

function defauts(champs: readonly Champ[], saisie: Saisie): Erreurs {
  return Object.fromEntries(
    champs.flatMap((champ) => {
      const message = defautDe(champ, saisie);
      return message ? [[champ, message]] : [];
    }),
  );
}

export function FormulaireInscription() {
  const [rang, setRang] = React.useState(0);
  /** Étapes déjà remplies : l'historique du navigateur n'en saute aucune. */
  const [remplies, setRemplies] = React.useState(0);
  const etape = ETAPES[rang]!;
  const derniere = rang === ETAPES.length - 1;

  const [saisie, setSaisie] = React.useState<Saisie>(VIDE);
  const [piege, setPiege] = React.useState("");
  const [erreurs, setErreurs] = React.useState<Erreurs>({});
  const [echec, setEchec] = React.useState<Echec | null>(null);
  const [enEnvoi, setEnEnvoi] = React.useState(false);
  const [envoyee, setEnvoyee] = React.useState<{
    reference: string;
    email: string;
  } | null>(null);
  /** Même saisie renvoyée après une coupure, même clé : l'API reconnaît le doublon. */
  const tentative = React.useRef<{ empreinte: string; cle: string } | null>(null);

  /** Ce qui prend le focus au prochain rendu : l'étape s'annonce, un défaut aussi. */
  const [annonce, annoncer] = React.useState<{ de: "etape" | "defauts" } | null>(
    null,
  );
  const entete = React.useRef<HTMLDivElement>(null);
  const resume = React.useRef<HTMLDivElement>(null);
  React.useEffect(() => {
    if (annonce) (annonce.de === "etape" ? entete : resume).current?.focus();
  }, [annonce]);

  React.useEffect(() => {
    // Page rechargée en route : la saisie est perdue, on repart du début.
    if (window.location.search) {
      window.history.replaceState(null, "", window.location.pathname);
    }
  }, []);
  React.useEffect(() => {
    function suivre() {
      const lue = new URLSearchParams(window.location.search).get("etape");
      setRang(Math.min(Math.max(Number(lue) || 1, 1) - 1, remplies));
      annoncer({ de: "etape" });
    }
    window.addEventListener("popstate", suivre);
    return () => window.removeEventListener("popstate", suivre);
  }, [remplies]);

  function aller(vers: number) {
    window.history.pushState(null, "", `?etape=${vers + 1}`);
    setRang(vers);
    annoncer({ de: "etape" });
  }

  function changer<C extends Champ>(champ: C, valeur: Saisie[C]) {
    setSaisie((avant) => ({ ...avant, [champ]: valeur }));
    if (erreurs[champ]) setErreurs((avant) => ({ ...avant, [champ]: undefined }));
  }

  /** Montre les défauts, à la première étape qui en a un. */
  function signaler(prochaines: Erreurs): boolean {
    const fautive = ETAPES.findIndex(({ champs }) =>
      champs.some((champ) => prochaines[champ]),
    );
    setErreurs(prochaines);
    if (fautive === -1) return false;
    if (fautive !== rang) aller(fautive);
    annoncer({ de: "defauts" });
    return true;
  }

  async function envoyer() {
    const corps = {
      ...saisie,
      student_estimate: effectif(saisie.student_estimate),
      website: piege,
    };
    const empreinte = JSON.stringify(corps);
    if (tentative.current?.empreinte !== empreinte) {
      tentative.current = { empreinte, cle: nouvelIdentifiant() };
    }
    setEnEnvoi(true);
    const resultat = await appelApi<{ reference: string }>("POST", ROUTE_DEPOT, {
      corps,
      cleIdempotence: tentative.current.cle,
    });
    setEnEnvoi(false);
    if (resultat.ok) {
      setEnvoyee({
        reference: resultat.donnees.reference,
        email: saisie.contact_email.trim(),
      });
      return;
    }
    if (
      resultat.code === "VALIDATION_ERROR" &&
      signaler(erreursParChamp(resultat.details, LIBELLES))
    ) {
      return;
    }
    setEchec(echecDe(resultat));
  }

  function continuer() {
    if (enEnvoi) return;
    setEchec(null);
    const champs = derniere ? ETAPES.flatMap((e) => e.champs) : etape.champs;
    if (signaler(defauts(champs, saisie))) return;
    if (derniere) {
      void envoyer();
    } else {
      setRemplies((avant) => Math.max(avant, rang + 1));
      aller(rang + 1);
    }
  }

  if (envoyee) {
    return (
      <Issue
        slot="demande-envoyee"
        issue={{
          ton: "succes",
          titre: "Votre demande est envoyée.",
          description: `Un e-mail avec un lien pour la suivre arrive à ${envoyee.email}. Rien reçu ? Regardez dans les messages indésirables.`,
        }}
      >
        <p className="text-small text-texte-2">
          Votre référence, à garder :{" "}
          <strong className="text-title font-semibold whitespace-nowrap text-texte-1 tabular">
            {envoyee.reference}
          </strong>
        </p>
        <p className="text-small text-texte-2">
          Nous gardons trois demandes par jour et par adresse e-mail ; les suivantes
          ne sont pas lues.
        </p>
        <div className="flex flex-col items-start pb-2 text-small">
          <button
            type="button"
            onClick={() => {
              setEnvoyee(null);
              annoncer({ de: "etape" });
            }}
            className={CLASSES_LIEN}
          >
            Corriger l&apos;adresse e-mail
          </button>
          <Link href={ROUTE_SUIVI} className={CLASSES_LIEN}>
            Redemander le lien de suivi
          </Link>
        </div>
        <Button asChild variant="secondary" className={CLASSES_BOUTON}>
          <Link href="/connexion">Retour à la connexion</Link>
        </Button>
      </Issue>
    );
  }

  const champ = (
    nom: ChampTexte,
    {
      aide,
      ...options
    }: { aide?: string } & Pick<
      React.ComponentProps<"input">,
      "type" | "inputMode" | "autoComplete" | "maxLength" | "autoCapitalize"
    >,
  ) => (
    <FormField
      id={nom}
      label={LIBELLES[nom]}
      required
      help={aide}
      error={erreurs[nom]}
    >
      {(controle) => (
        <Input
          {...controle}
          {...options}
          name={nom}
          value={saisie[nom]}
          disabled={enEnvoi}
          onChange={(evenement) => changer(nom, evenement.target.value)}
          className={CLASSES_CHAMP}
        />
      )}
    </FormField>
  );

  return (
    <div className="flex flex-col gap-8">
      <div ref={entete} tabIndex={-1} className="flex flex-col gap-4 outline-none">
        <p className="text-small font-medium text-texte-2">
          Étape {rang + 1} sur {ETAPES.length}
        </p>
        <EnteteEtape titre={etape.titre} precision={etape.precision}>
          {rang === 0
            ? "Nous étudions votre demande et vous répondons par e-mail. Aucun compte n'est créé avant notre accord."
            : null}
        </EnteteEtape>
      </div>

      <form
        noValidate
        onSubmit={(evenement) => {
          evenement.preventDefault();
          continuer();
        }}
        className="flex flex-col gap-5"
      >
        <EchecEnvoi echec={echec} surReprise={continuer} />
        <FormErrorSummary
          ref={resume}
          errors={etape.champs.flatMap((nom) => {
            const message = erreurs[nom];
            return message
              ? [{ fieldId: nom, label: LIBELLES[nom], message }]
              : [];
          })}
        />

        {rang === 0 ? (
          <>
            {champ("school_name", {
              autoComplete: "organization",
              maxLength: 200,
            })}
            <FormField
              id="levels"
              label={LIBELLES.levels}
              required
              group
              error={erreurs.levels}
            >
              {(controle) => (
                <div
                  id={controle.id}
                  role="group"
                  aria-label={LIBELLES.levels}
                  aria-describedby={controle["aria-describedby"]}
                  className="flex flex-col"
                >
                  {NIVEAUX.map(({ valeur, libelle }) => (
                    <div key={valeur} className="flex min-h-11 items-center gap-3">
                      <Checkbox
                        id={`niveau-${valeur}`}
                        checked={saisie.levels.includes(valeur)}
                        onCheckedChange={(coche) =>
                          changer(
                            "levels",
                            coche === true
                              ? [...saisie.levels, valeur]
                              : saisie.levels.filter((niveau) => niveau !== valeur),
                          )
                        }
                      />
                      <label
                        htmlFor={`niveau-${valeur}`}
                        className="flex-1 py-2 text-body"
                      >
                        {libelle}
                      </label>
                    </div>
                  ))}
                </div>
              )}
            </FormField>
            {champ("student_estimate", {
              inputMode: "numeric",
              autoComplete: "off",
              maxLength: 7,
              aide: "Même approximatif.",
            })}
          </>
        ) : null}

        {rang === 1 ? (
          <>
            <FormField
              id="province"
              label={LIBELLES.province}
              required
              error={erreurs.province}
            >
              {(controle) => (
                <span className="relative flex">
                  {/* Liste du système : la plus légère, et la plus sûre au doigt. */}
                  <select
                    {...controle}
                    name="province"
                    value={saisie.province}
                    onChange={(evenement) =>
                      changer("province", evenement.target.value)
                    }
                    className={cn(
                      "w-full appearance-none pr-11",
                      CLASSES_CONTOUR_CHAMP,
                      CLASSES_CHAMP,
                    )}
                  >
                    <option value="" disabled>
                      Choisir…
                    </option>
                    {PROVINCES.map((province) => (
                      <option key={province} value={province}>
                        {province}
                      </option>
                    ))}
                  </select>
                  <ChevronDown
                    aria-hidden="true"
                    className="pointer-events-none absolute top-1/2 right-4 size-4.5 -translate-y-1/2 text-texte-3"
                  />
                </span>
              )}
            </FormField>
            {champ("city", { autoComplete: "address-level2", maxLength: 100 })}
            {champ("address", {
              autoComplete: "street-address",
              maxLength: 300,
              aide: "Numéro, avenue, commune, quartier.",
            })}
          </>
        ) : null}

        {rang === 2 ? (
          <>
            {champ("contact_name", { autoComplete: "name", maxLength: 150 })}
            {champ("contact_role", {
              autoComplete: "organization-title",
              maxLength: 100,
              aide: "Promoteur, directrice, préfet des études…",
            })}
            {champ("contact_email", {
              type: "email",
              inputMode: "email",
              autoComplete: "email",
              autoCapitalize: "none",
              maxLength: 254,
              aide: "Notre réponse y arrivera.",
            })}
            {champ("contact_phone", {
              type: "tel",
              inputMode: "tel",
              autoComplete: "tel",
              maxLength: 30,
            })}
            <FormField
              id="message"
              label={LIBELLES.message}
              optional
              help="Numéro d'agrément, ouverture prochaine…"
              error={erreurs.message}
            >
              {(controle) => (
                <Textarea
                  {...controle}
                  name="message"
                  rows={3}
                  maxLength={TAILLE_MESSAGE}
                  value={saisie.message}
                  disabled={enEnvoi}
                  onChange={(evenement) => changer("message", evenement.target.value)}
                />
              )}
            </FormField>
            <div className="flex items-start gap-3 pt-1">
              <Checkbox
                id="consent"
                checked={saisie.consent}
                disabled={enEnvoi}
                onCheckedChange={(coche) => changer("consent", coche === true)}
                aria-invalid={erreurs.consent ? true : undefined}
                aria-describedby={
                  erreurs.consent ? "consent-error consent-aide" : "consent-aide"
                }
              />
              <div className="flex flex-col gap-1">
                <label htmlFor="consent" className="text-small leading-5.5 font-medium">
                  J&apos;accepte que ces informations servent à étudier ma demande et à
                  me répondre.
                </label>
                {erreurs.consent ? (
                  <p id="consent-error" role="alert" className="text-caption text-danger">
                    {erreurs.consent}
                  </p>
                ) : null}
                <p id="consent-aide" className="text-caption text-texte-2">
                  Elles ne servent à rien d&apos;autre. La demande s&apos;efface{" "}
                  {CONSERVATION_JOURS} jours après notre réponse.
                </p>
              </div>
            </div>
            {/* Invisible, hors tabulation : seul un robot le remplit. */}
            <div aria-hidden="true" className="sr-only">
              <label htmlFor="website">Laissez ce champ vide</label>
              <input
                id="website"
                name="website"
                tabIndex={-1}
                autoComplete="off"
                value={piege}
                onChange={(evenement) => setPiege(evenement.target.value)}
              />
            </div>
          </>
        ) : null}

        <BoutonEtape
          type="submit"
          loading={enEnvoi}
          loadingText="Envoi en cours…"
          className="mt-2"
        >
          {derniere ? "Envoyer ma demande" : "Continuer"}
        </BoutonEtape>

        {rang === 0 ? (
          <div className="flex flex-col items-start text-small text-texte-2">
            <p>
              Demande déjà déposée ?{" "}
              <Link href={ROUTE_SUIVI} className={CLASSES_LIEN}>
                Suivre ma demande
              </Link>
            </p>
            <LienConnexion />
          </div>
        ) : (
          <button
            type="button"
            disabled={enEnvoi}
            onClick={() => aller(rang - 1)}
            className={cn(CLASSES_LIEN, "self-start text-small")}
          >
            <ArrowLeft aria-hidden="true" className="size-4.5" />
            Étape précédente
          </button>
        )}
      </form>
    </div>
  );
}
