"use client";

/** Compte de connexion d'un employé : un compte existant, à une personne. */

import * as React from "react";
import Link from "next/link";
import { CircleSlash } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampRecherche,
  Formulaire,
  choixRequis,
  useFormulaire,
} from "@/components/formulaire";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { SectionPage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { pluriel } from "@/features/personnel/libelles";
import type { Compte, Employe } from "@/features/personnel/types";
import { useEcriture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";

function FormulaireRattachement({
  employe,
  surFin,
}: {
  employe: Employe;
  surFin: () => void;
}) {
  const { peut } = usePermissions();
  const formulaire = useFormulaire({
    schema: z.object({ user_id: choixRequis("Choisissez un compte.") }),
    valeurs: { user_id: "" },
  });
  const rattacher = useEcriture<{ user_id: string }, Employe>({
    chemin: `/staff/employees/${employe.id}/account`,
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
      {peut("user.create") ? (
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

export function SectionCompte({ employe }: { employe: Employe }) {
  const { peutTout } = usePermissions();
  const modifiable = peutTout(["employee.update", "user.read"]);
  const enActivite =
    employe.status === "active" || employe.status === "on_leave";
  const [ouvert, setOuvert] = React.useState(false);
  const [detachement, setDetachement] = React.useState(false);
  const detacher = useEcriture<void, Employe>({
    methode: "DELETE",
    chemin: `/staff/employees/${employe.id}/account?version=${employe.version}`,
    invalide: ["/staff"],
    succes: "Compte détaché.",
    apresSucces: () => setDetachement(false),
  });
  const { account } = employe;

  return (
    <SectionPage titre="Compte de connexion">
      {account ? (
        <div className="flex flex-col gap-1 text-small">
          <span className="font-medium break-all">{account.email}</span>
          {account.status === "active" ? (
            <span className="text-texte-2">
              Actif
              {account.active_sessions > 0
                ? `, ${pluriel(account.active_sessions, "session ouverte", "sessions ouvertes")}`
                : ", aucune session ouverte"}
            </span>
          ) : (
            <Statut ton="warning" icone={CircleSlash}>
              Accès suspendu
            </Statut>
          )}
        </div>
      ) : (
        <p className="text-small text-texte-2">
          {employe.has_account
            ? "Un compte est rattaché à cette personne."
            : "Aucun compte : cette personne n'utilise pas l'application."}
        </p>
      )}
      {modifiable && account ? (
        <Button
          variant="danger"
          className="-ml-4.5 self-start"
          onClick={() => setDetachement(true)}
        >
          Détacher le compte
        </Button>
      ) : modifiable && enActivite && !employe.has_account ? (
        <Button
          variant="secondary"
          className="self-start"
          onClick={() => setOuvert(true)}
        >
          Rattacher un compte
        </Button>
      ) : null}

      <Sheet open={ouvert} onOpenChange={setOuvert}>
        <SheetContent
          titre="Rattacher un compte"
          description={`Le compte ouvrira à ${employe.display_name} ses classes, ses cours et ses fiches de paie.`}
        >
          <FormulaireRattachement
            employe={employe}
            surFin={() => setOuvert(false)}
          />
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
            {account?.email} reste ouvert, mais ne donne plus accès aux classes
            ni aux fiches de paie de {employe.display_name}.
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
