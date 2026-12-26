"use client";

import * as React from "react";
import { Alerte } from "@/components/patterns/alerte";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { messageErreurInvitation } from "@/features/plateforme/messages-plateforme";
import {
  renvoyerInvitation,
  type EtablissementPlateforme,
  type PremiereInvitation,
} from "@/lib/api/plateforme";
import { formatDate, formatTime } from "@/lib/format";

const moment = (date: string) => `${formatDate(date)} à ${formatTime(date)}`;

/** Où en est l'invitation du premier administrateur, en une phrase. */
export function phraseInvitation(invitation: PremiereInvitation): string | null {
  const { status, expires_at } = invitation;
  switch (status) {
    case "pending":
      return expires_at
        ? `Invitation envoyée, valable jusqu'au ${moment(expires_at)}.`
        : "Invitation envoyée.";
    case "expired":
      return expires_at
        ? `Invitation expirée le ${moment(expires_at)}.`
        : "Invitation expirée.";
    case "accepted":
      return "Invitation acceptée.";
    case "revoked":
      return "Invitation annulée.";
    default:
      return invitation.owner_active ? null : "Aucun administrateur invité.";
  }
}

/** L'école peut encore recevoir son premier administrateur. */
export function peutRenvoyer(tenant: EtablissementPlateforme): boolean {
  return (
    tenant.first_invitation?.owner_active === false &&
    (tenant.status === "configuration" || tenant.status === "active")
  );
}

/**
 * Renvoie l'invitation du premier administrateur, à la même adresse ou à une
 * adresse corrigée (US-05-01). L'ancien lien ne vaut alors plus rien.
 */
export function RenvoiInvitation({
  tenantId,
  nom,
  email,
  surRenvoi,
}: {
  tenantId: string;
  nom: string;
  email: string;
  surRenvoi?: (invitation: PremiereInvitation) => void;
}) {
  const [adresse, setAdresse] = React.useState(email);
  const [envoi, setEnvoi] = React.useState(false);
  const [erreur, setErreur] = React.useState<string | null>(null);
  const [issue, setIssue] = React.useState<{
    email: string;
    expireLe: string;
    partie: boolean;
  } | null>(null);
  const idChamp = React.useId();

  async function envoyer(evenement: React.FormEvent<HTMLFormElement>) {
    evenement.preventDefault();
    if (envoi) return;
    setErreur(null);
    setIssue(null);
    if (adresse.trim() === "") {
      setErreur("Indiquez l'adresse du premier administrateur.");
      return;
    }
    setEnvoi(true);
    const resultat = await renvoyerInvitation(tenantId, adresse.trim());
    setEnvoi(false);
    if (!resultat.ok) {
      setErreur(messageErreurInvitation(resultat.code));
      return;
    }
    const { email: destinataire, expires_at } = resultat.invitation;
    setIssue({
      email: destinataire,
      expireLe: expires_at,
      partie: resultat.emailSent,
    });
    surRenvoi?.({
      status: "pending",
      email: destinataire,
      expires_at,
      owner_active: false,
    });
  }

  return (
    <form
      noValidate
      onSubmit={(evenement) => void envoyer(evenement)}
      className="flex max-w-formulaire flex-col gap-4"
    >
      <FormField
        id={idChamp}
        label="Adresse du premier administrateur"
        required
        error={erreur ?? undefined}
        help="Corrigez-la au besoin. L'ancien lien ne vaudra plus rien."
      >
        {(controle) => (
          <Input
            {...controle}
            type="email"
            name="email"
            autoComplete="off"
            autoCapitalize="none"
            spellCheck={false}
            value={adresse}
            disabled={envoi}
            onChange={(evenement) => {
              setAdresse(evenement.target.value);
              setErreur(null);
            }}
          />
        )}
      </FormField>
      {issue ? (
        issue.partie ? (
          <Alerte ton="succes" titre={`Invitation envoyée à ${issue.email}.`}>
            Elle est valable jusqu&apos;au {moment(issue.expireLe)}.
          </Alerte>
        ) : (
          <Alerte
            ton="danger"
            titre={`L'invitation n'a pas pu partir à ${issue.email}.`}
          >
            Vérifiez l&apos;envoi des e-mails, puis renvoyez-la.
          </Alerte>
        )
      ) : null}
      <Button
        type="submit"
        variant="secondary"
        className="self-start"
        loading={envoi}
        loadingText="Envoi…"
        aria-label={`Renvoyer l'invitation pour ${nom}`}
      >
        Renvoyer l&apos;invitation
      </Button>
    </form>
  );
}
