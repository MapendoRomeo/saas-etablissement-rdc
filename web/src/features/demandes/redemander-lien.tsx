"use client";

import * as React from "react";
import Link from "next/link";
import { FormErrorSummary } from "@/components/patterns/form-error-summary";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  BoutonEtape,
  CLASSES_BOUTON,
  CLASSES_CHAMP,
} from "@/features/auth/bouton-etape";
import { EnteteEtape } from "@/features/auth/cadre";
import { Issue } from "@/features/auth/issue";
import { LienConnexion } from "@/features/auth/lien-connexion";
import { erreursParChamp, ROUTE_DEPOT } from "@/features/demandes/donnees";
import { EchecEnvoi, echecDe, type Echec } from "@/features/demandes/echec-envoi";
import { appelApi } from "@/lib/api/client";
import { normaliserEmail, validateEmail } from "@/lib/email";

/**
 * Redemander le lien de suivi d'une demande (UX-PLT-02), par sa référence et l'adresse
 * donnée avec elle. Le lien ne part que par e-mail et la réponse est toujours la même :
 * cet écran ne dit jamais si une demande existe.
 */

type Champ = "reference" | "email";
type Erreurs = Partial<Record<Champ, string>>;

const LIBELLES: Record<Champ, string> = {
  reference: "Référence",
  email: "Adresse e-mail",
};

/** Mêmes règles que l'API : ni la casse, ni les espaces, ni le tiret ne comptent. */
function defautReference(saisie: string): string | undefined {
  const signes = saisie.replace(/[^a-z\d]/gi, "").toUpperCase();
  return /^[A-HJKMNP-Z2-9]{8}$/.test(signes)
    ? undefined
    : "Référence invalide. Exemple : K7QM-2XRT.";
}

export function RedemanderLien({
  annonce = false,
}: {
  /** Remplace un autre écran : son titre prend le focus. */
  annonce?: boolean;
}) {
  const [saisie, setSaisie] = React.useState({ reference: "", email: "" });
  const [erreurs, setErreurs] = React.useState<Erreurs>({});
  const [echec, setEchec] = React.useState<Echec | null>(null);
  const [phase, setPhase] = React.useState<"saisie" | "envoi" | "envoye">("saisie");
  /** Ce qui prend le focus au prochain rendu : le titre, ou les défauts. */
  const [cible, viser] = React.useState<{ de: "titre" | "defauts" } | null>(
    annonce ? { de: "titre" } : null,
  );
  const entete = React.useRef<HTMLDivElement>(null);
  const resume = React.useRef<HTMLDivElement>(null);
  React.useEffect(() => {
    if (cible) (cible.de === "titre" ? entete : resume).current?.focus();
  }, [cible]);

  const enEnvoi = phase === "envoi";

  function signaler(prochaines: Erreurs): boolean {
    setErreurs(prochaines);
    if (!prochaines.reference && !prochaines.email) return false;
    viser({ de: "defauts" });
    return true;
  }

  async function envoyer() {
    if (enEnvoi) return;
    setEchec(null);
    const defauts: Erreurs = {
      reference: defautReference(saisie.reference),
      email: validateEmail(saisie.email) ?? undefined,
    };
    if (signaler(defauts)) return;
    setPhase("envoi");
    const resultat = await appelApi("POST", `${ROUTE_DEPOT}/resend`, {
      corps: { reference: saisie.reference, email: normaliserEmail(saisie.email) },
    });
    setPhase(resultat.ok ? "envoye" : "saisie");
    if (resultat.ok) return;
    if (
      resultat.code === "VALIDATION_ERROR" &&
      signaler(erreursParChamp(resultat.details, LIBELLES))
    ) {
      return;
    }
    setEchec(echecDe(resultat));
  }

  if (phase === "envoye") {
    return (
      <Issue
        slot="lien-redemande"
        issue={{
          ton: "info",
          titre: "Regardez vos e-mails.",
          description:
            "Si une demande porte cette référence et cette adresse, son lien de suivi y repart. Regardez aussi dans les messages indésirables.",
        }}
      >
        <p className="pb-2 text-small text-texte-2">
          Rien reçu ? Attendez deux minutes avant de recommencer. Un lien se
          redemande trois fois au plus.
        </p>
        <Button
          variant="secondary"
          className={CLASSES_BOUTON}
          onClick={() => {
            setPhase("saisie");
            viser({ de: "titre" });
          }}
        >
          Recommencer
        </Button>
        <Button asChild variant="ghost" className={CLASSES_BOUTON}>
          <Link href="/connexion">Retour à la connexion</Link>
        </Button>
      </Issue>
    );
  }

  const champ = (
    nom: Champ,
    aide: string,
    options: React.ComponentProps<"input">,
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
          spellCheck={false}
          value={saisie[nom]}
          disabled={enEnvoi}
          onChange={(evenement) => {
            const { value } = evenement.target;
            setSaisie((avant) => ({ ...avant, [nom]: value }));
            if (erreurs[nom]) {
              setErreurs((avant) => ({ ...avant, [nom]: undefined }));
            }
          }}
          className={CLASSES_CHAMP}
        />
      )}
    </FormField>
  );

  return (
    <div className="flex flex-col gap-8">
      <div ref={entete} tabIndex={-1} className="outline-none">
        <EnteteEtape titre="Suivre ma demande">
          Ouvrez le lien reçu par e-mail après votre demande. Vous ne l&apos;avez
          plus&nbsp;? Nous vous le renvoyons.
        </EnteteEtape>
      </div>
      <form
        noValidate
        onSubmit={(evenement) => {
          evenement.preventDefault();
          void envoyer();
        }}
        className="flex flex-col gap-5"
      >
        <EchecEnvoi echec={echec} surReprise={() => void envoyer()} />
        <FormErrorSummary
          ref={resume}
          errors={(["reference", "email"] as const).flatMap((nom) => {
            const message = erreurs[nom];
            return message
              ? [{ fieldId: nom, label: LIBELLES[nom], message }]
              : [];
          })}
        />
        {champ("reference", "Huit lettres et chiffres, comme K7QM-2XRT.", {
          autoComplete: "off",
          autoCapitalize: "characters",
          maxLength: 20,
        })}
        {champ("email", "Celle que vous avez donnée avec la demande.", {
          type: "email",
          inputMode: "email",
          autoComplete: "email",
          autoCapitalize: "none",
          maxLength: 254,
        })}
        <BoutonEtape
          type="submit"
          loading={enEnvoi}
          loadingText="Envoi en cours…"
          className="mt-2"
        >
          Recevoir mon lien
        </BoutonEtape>
        <LienConnexion />
      </form>
    </div>
  );
}
