"use client";

/**
 * Compte de connexion d'un membre du personnel : un seul par personne, et à elle seule.
 * L'employé et l'enseignant sans fiche d'employé (FR-TCH-001) ont la même section ; le
 * second s'invite aussi depuis sa fiche, et retrouve ses cours en acceptant.
 */

import * as React from "react";
import Link from "next/link";
import { CircleSlash, MailCheck } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampRecherche,
  ChampTexte,
  Formulaire,
  choixRequis,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { SectionPage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { pluriel } from "@/features/personnel/libelles";
import type { Compte, Employe, Enseignant } from "@/features/personnel/types";
import { useEcriture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { usePermissions } from "@/lib/session";

/** À qui est ce compte, et par où il se gère. */
type Porteur = {
  /** `/staff/employees/{id}`, ou `/staff/teachers/{id}` sans fiche d'employé. */
  chemin: string;
  nom: string;
  enActivite: boolean;
  aUnCompte: boolean;
  compte: Employe["account"];
  version: number;
  modifiable: boolean;
  /** Ce que le compte lui ouvre, en mots. */
  ouvre: string;
  /** Invitation depuis la fiche ; absente pour un employé. */
  invitation?: {
    possible: boolean;
    enAttente: { email: string; expires_at: string } | null;
  };
};

function FormulaireRattachement({
  porteur,
  surFin,
}: {
  porteur: Porteur;
  surFin: () => void;
}) {
  const { peut } = usePermissions();
  const formulaire = useFormulaire({
    schema: z.object({ user_id: choixRequis("Choisissez un compte.") }),
    valeurs: { user_id: "" },
  });
  const rattacher = useEcriture<{ user_id: string }>({
    chemin: `${porteur.chemin}/account`,
    invalide: ["/staff"],
    succes: "Compte rattaché.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={rattacher.mutateAsync}>
      <ChampRecherche<Compte>
        nom="user_id"
        libelle="Compte"
        chemin="/staff/accounts"
        parametres={{ available: true }}
        cleDe={(compte) => compte.user_id}
        libelleDe={(compte) => compte.email}
        detailDe={(compte) => compte.roles.join(", ")}
        invite="Rechercher une adresse e-mail"
        aucun="Aucun compte libre ne correspond."
      />
      {!porteur.invitation && peut("user.create") ? (
        <p className="text-small text-texte-2">
          Cette personne n&apos;a pas encore de compte ?{" "}
          <Link
            href="/administration/utilisateurs/inviter"
            className="text-action underline-offset-4 hover:underline"
          >
            Invitez-la
          </Link>
          , puis rattachez-le ici.
        </p>
      ) : null}
      <ActionsFormulaire
        libelle="Rattacher le compte"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

const schemaInvitation = z.object({
  email: texteRequis("Indiquez l'adresse e-mail à inviter.", 254).refine(
    (adresse) => z.email().safeParse(adresse).success,
    "Indiquez une adresse e-mail valide.",
  ),
});

function FormulaireInvitation({
  porteur,
  surFin,
}: {
  porteur: Porteur;
  surFin: () => void;
}) {
  const [echecEnvoi, setEchecEnvoi] = React.useState(false);
  const formulaire = useFormulaire({
    schema: schemaInvitation,
    valeurs: { email: porteur.invitation?.enAttente?.email ?? "" },
  });
  const inviter = useEcriture<
    z.output<typeof schemaInvitation>,
    { invitation_email_sent: boolean }
  >({
    chemin: `${porteur.chemin}/invitation`,
    invalide: ["/staff"],
    succes: ({ invitation_email_sent }) =>
      invitation_email_sent ? "Invitation envoyée." : "Invitation créée.",
    apresSucces: ({ invitation_email_sent }) => {
      if (invitation_email_sent) surFin();
      else setEchecEnvoi(true);
    },
  });
  return (
    <>
      {echecEnvoi ? (
        <Alerte
          ton="attention"
          titre="L'invitation est créée, mais l'e-mail n'est pas parti"
        >
          Vérifiez l&apos;adresse, puis renvoyez l&apos;invitation : la
          précédente sera annulée.
        </Alerte>
      ) : null}
      <Formulaire formulaire={formulaire} surEnvoi={inviter.mutateAsync}>
        <ChampTexte
          nom="email"
          libelle="Adresse e-mail personnelle"
          type="email"
          inputMode="email"
          aide="Elle servira à se connecter."
        />
        <ActionsFormulaire
          libelle="Envoyer l'invitation"
          libelleEnCours="Envoi…"
          surAnnulation={surFin}
        />
      </Formulaire>
    </>
  );
}

function CompteDe({ porteur }: { porteur: Porteur }) {
  const { compte, nom, modifiable, invitation } = porteur;
  const [ouvert, setOuvert] = React.useState<
    "rattachement" | "invitation" | null
  >(null);
  const [detachement, setDetachement] = React.useState(false);
  const detacher = useEcriture({
    methode: "DELETE",
    chemin: `${porteur.chemin}/account?version=${porteur.version}`,
    invalide: ["/staff"],
    succes: "Compte détaché.",
    apresSucces: () => setDetachement(false),
  });
  const enAttente = invitation?.enAttente ?? null;
  const fermer = () => setOuvert(null);

  return (
    <SectionPage titre="Compte de connexion">
      {compte ? (
        <div className="flex flex-col gap-1 text-small">
          <span className="font-medium break-all">{compte.email}</span>
          {compte.status === "active" ? (
            <span className="text-texte-2">
              Actif
              {compte.active_sessions > 0
                ? `, ${pluriel(compte.active_sessions, "session ouverte", "sessions ouvertes")}`
                : ", aucune session ouverte"}
            </span>
          ) : (
            <Statut ton="warning" icone={CircleSlash}>
              Accès suspendu
            </Statut>
          )}
        </div>
      ) : enAttente ? (
        <div className="flex flex-col gap-1 text-small">
          <span className="font-medium break-all">{enAttente.email}</span>
          <Statut ton="info" icone={MailCheck}>
            Invitation en attente jusqu&apos;au{" "}
            {formatDate(enAttente.expires_at)}
          </Statut>
        </div>
      ) : (
        <p className="text-small text-texte-2">
          {porteur.aUnCompte
            ? "Un compte est rattaché à cette personne."
            : "Aucun compte : cette personne n'utilise pas l'application."}
        </p>
      )}
      {modifiable && compte ? (
        <Button
          variant="danger"
          className="-ml-4.5 self-start"
          onClick={() => setDetachement(true)}
        >
          Détacher le compte
        </Button>
      ) : modifiable && porteur.enActivite && !porteur.aUnCompte ? (
        <div className="flex flex-wrap gap-2">
          {invitation?.possible ? (
            <Button
              variant="secondary"
              onClick={() => setOuvert("invitation")}
            >
              {enAttente ? "Renvoyer l'invitation" : "Inviter par e-mail"}
            </Button>
          ) : null}
          <Button
            variant={invitation?.possible ? "ghost" : "secondary"}
            onClick={() => setOuvert("rattachement")}
          >
            Rattacher un compte
          </Button>
        </div>
      ) : null}

      <Sheet
        open={ouvert !== null}
        onOpenChange={(suivant) => {
          if (!suivant) fermer();
        }}
      >
        <SheetContent
          titre={
            ouvert === "invitation" ? `Inviter ${nom}` : "Rattacher un compte"
          }
          description={`Le compte ouvrira à ${nom} ${porteur.ouvre}.`}
        >
          {ouvert === "invitation" ? (
            <FormulaireInvitation porteur={porteur} surFin={fermer} />
          ) : ouvert === "rattachement" ? (
            <FormulaireRattachement porteur={porteur} surFin={fermer} />
          ) : null}
        </SheetContent>
      </Sheet>
      <ConfirmDialog
        open={detachement}
        onOpenChange={(suivant) => {
          setDetachement(suivant);
          if (!suivant) detacher.reset();
        }}
        title="Détacher ce compte ?"
        description={
          <p>
            {compte?.email} reste ouvert, mais n&apos;ouvre plus à {nom}{" "}
            {porteur.ouvre}.
          </p>
        }
        confirmLabel="Détacher"
        variant="destructive"
        loading={detacher.isPending}
        error={detacher.error?.message}
        onConfirm={() => detacher.mutate()}
      />
    </SectionPage>
  );
}

export function SectionCompte({ employe }: { employe: Employe }) {
  const { peutTout } = usePermissions();
  return (
    <CompteDe
      porteur={{
        chemin: `/staff/employees/${employe.id}`,
        nom: employe.display_name,
        enActivite:
          employe.status === "active" || employe.status === "on_leave",
        aUnCompte: employe.has_account,
        compte: employe.account,
        version: employe.version,
        modifiable: peutTout(["employee.update", "user.read"]),
        ouvre: "ses classes, ses cours et ses fiches de paie",
      }}
    />
  );
}

/**
 * Enseignant sans fiche d'employé. Rien sans `user.read` : l'API ne donne alors ni son
 * compte, ni son invitation.
 */
export function SectionCompteEnseignant({
  enseignant,
}: {
  enseignant: Enseignant;
}) {
  const { peut, peutTout } = usePermissions();
  if (enseignant.employee || enseignant.account === undefined) return null;
  return (
    <CompteDe
      porteur={{
        chemin: `/staff/teachers/${enseignant.id}`,
        nom: enseignant.display_name,
        enActivite: enseignant.status === "active",
        aUnCompte: enseignant.has_account,
        compte: enseignant.account,
        version: enseignant.version,
        modifiable: peutTout(["teacher.manage", "user.read"]),
        ouvre: "ses classes et ses cours",
        invitation: {
          possible: peut("user.create"),
          enAttente: enseignant.invitation ?? null,
        },
      }}
    />
  );
}
