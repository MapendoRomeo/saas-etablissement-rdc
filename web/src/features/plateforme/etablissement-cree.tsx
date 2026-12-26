"use client";

import * as React from "react";
import Link from "next/link";
import { Alerte } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import { RenvoiInvitation } from "@/features/plateforme/invitation-administrateur";
import { messageErreurCycleVie } from "@/features/plateforme/messages-plateforme";
import {
  changerStatutTenant,
  type InvitationAdminInitial,
  type TenantProvisionne,
} from "@/lib/api/plateforme";
import { formatDate, formatTime } from "@/lib/format";

const MOTIF_OUVERTURE = "Ouverture à la création de l'établissement.";

type Ouverture =
  | { etape: "a_faire" | "en_cours" | "faite" }
  | { etape: "echec"; message: string };

/**
 * Ce qui reste à faire après une création : un établissement « en
 * configuration » accepte l'invitation de son administrateur, mais refuse sa
 * connexion. L'ouvrir ici évite qu'il s'en aperçoive le premier.
 */
export function EtablissementCree({
  tenant,
  invitation,
  emailSent,
  surAutre,
}: {
  tenant: TenantProvisionne;
  invitation: InvitationAdminInitial;
  emailSent: boolean;
  surAutre: () => void;
}) {
  const [ouverture, setOuverture] = React.useState<Ouverture>({ etape: "a_faire" });
  const titre = React.useRef<HTMLHeadingElement>(null);
  React.useEffect(() => titre.current?.focus(), []);

  async function ouvrir() {
    setOuverture({ etape: "en_cours" });
    const reponse = await changerStatutTenant(tenant.id, "activate", MOTIF_OUVERTURE);
    setOuverture(
      reponse.ok
        ? { etape: "faite" }
        : { etape: "echec", message: messageErreurCycleVie(reponse.code) },
    );
  }

  const echeance = `${formatDate(invitation.expires_at)} à ${formatTime(invitation.expires_at)}`;
  return (
    <section data-slot="etablissement-provisionne" className="flex flex-col gap-6">
      <div className="flex flex-col gap-2">
        <h2
          ref={titre}
          tabIndex={-1}
          className="text-heading font-semibold break-words outline-none"
        >
          {tenant.name} est créé.
        </h2>
        {emailSent ? (
          <p className="text-body text-texte-2">
            L&apos;invitation est partie à{" "}
            <span className="font-medium text-texte-1">{invitation.email}</span>. Elle
            est valable jusqu&apos;au {echeance}.
          </p>
        ) : null}
      </div>
      {emailSent ? null : (
        <>
          <Alerte ton="danger" titre={`L'invitation n'a pas pu partir à ${invitation.email}.`}>
            L&apos;établissement est bien créé. Vérifiez l&apos;envoi des e-mails, puis
            renvoyez l&apos;invitation.
          </Alerte>
          <RenvoiInvitation
            tenantId={tenant.id}
            nom={tenant.name}
            email={invitation.email}
          />
        </>
      )}
      <div aria-live="polite">
        {ouverture.etape === "faite" ? (
          <Alerte ton="succes" titre="L'établissement est ouvert.">
            Son administrateur pourra se connecter dès qu&apos;il aura choisi son mot de
            passe.
          </Alerte>
        ) : (
          <Alerte ton="attention" titre="Il reste à l'ouvrir.">
            D&apos;ici là, son administrateur peut choisir son mot de passe, mais pas se
            connecter.
          </Alerte>
        )}
      </div>
      {ouverture.etape === "echec" ? (
        <Alerte ton="danger" titre={ouverture.message} />
      ) : null}
      <div className="flex flex-wrap gap-3">
        {ouverture.etape === "faite" ? null : (
          <Button
            type="button"
            onClick={() => void ouvrir()}
            loading={ouverture.etape === "en_cours"}
            loadingText="Ouverture…"
          >
            Ouvrir l&apos;établissement
          </Button>
        )}
        <Button asChild variant="secondary">
          <Link href="/plateforme/etablissements">Voir les établissements</Link>
        </Button>
        <Button type="button" variant="ghost" onClick={surAutre}>
          Créer un autre établissement
        </Button>
      </div>
    </section>
  );
}
