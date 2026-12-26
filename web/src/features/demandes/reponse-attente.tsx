"use client";

import * as React from "react";
import { FormField } from "@/components/patterns/form-field";
import { Textarea } from "@/components/ui/textarea";
import { BoutonEtape } from "@/features/auth/bouton-etape";
import {
  erreursParChamp,
  ROUTE_DEPOT,
  TAILLE_MESSAGE,
  type SuiviDemande,
} from "@/features/demandes/donnees";
import { EchecEnvoi, echecDe, type Echec } from "@/features/demandes/echec-envoi";
import { appelApi } from "@/lib/api/client";

/**
 * Répondre, depuis la page de suivi, à ce que demande une mise en attente : la demande
 * repasse à l'étude sans que rien soit ressaisi (UC-SAS-002, A1).
 */
export function ReponseAttente({
  token,
  surReponse,
  surChangement,
}: {
  token: string;
  surReponse: (suivi: SuiviDemande) => void;
  /** La demande n'attend plus de réponse : déjà envoyée, ou tranchée entre-temps. */
  surChangement: () => void;
}) {
  const [message, setMessage] = React.useState("");
  const [defaut, setDefaut] = React.useState<string>();
  const [echec, setEchec] = React.useState<Echec | null>(null);
  const [enEnvoi, setEnEnvoi] = React.useState(false);
  const zone = React.useRef<HTMLTextAreaElement>(null);

  function refuser(motif: string) {
    setDefaut(motif);
    zone.current?.focus();
  }

  async function envoyer() {
    if (enEnvoi) return;
    setEchec(null);
    if (message.trim() === "") return refuser("Écrivez votre réponse.");
    setEnEnvoi(true);
    const resultat = await appelApi<SuiviDemande>(
      "POST",
      `${ROUTE_DEPOT}/${encodeURIComponent(token)}/reply`,
      { corps: { message } },
    );
    setEnEnvoi(false);
    if (resultat.ok) return surReponse(resultat.donnees);
    if (resultat.statut === 404 || resultat.statut === 409) return surChangement();
    const { message: motif } = erreursParChamp(resultat.details, { message: "" });
    if (motif) return refuser(motif);
    setEchec(echecDe(resultat));
  }

  return (
    <form
      noValidate
      onSubmit={(evenement) => {
        evenement.preventDefault();
        void envoyer();
      }}
      className="flex flex-col gap-5"
    >
      <EchecEnvoi echec={echec} surReprise={() => void envoyer()} />
      <FormField id="message" label="Votre réponse" required error={defaut}>
        {(controle) => (
          <Textarea
            {...controle}
            ref={zone}
            name="message"
            rows={4}
            maxLength={TAILLE_MESSAGE}
            value={message}
            readOnly={enEnvoi}
            onChange={(evenement) => {
              setMessage(evenement.target.value);
              setDefaut(undefined);
            }}
          />
        )}
      </FormField>
      <BoutonEtape type="submit" loading={enEnvoi} loadingText="Envoi en cours…">
        Envoyer ma réponse
      </BoutonEtape>
    </form>
  );
}
