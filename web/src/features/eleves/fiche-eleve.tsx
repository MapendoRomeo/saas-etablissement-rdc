"use client";

import * as React from "react";
import { z } from "zod";
import Link from "next/link";
import {
  Archive,
  ArchiveRestore,
  ArrowLeftRight,
  Camera,
  CircleAlert,
  CircleCheck,
  CircleX,
  Clock,
  Flag,
  LogOut,
  Mail,
  School,
} from "lucide-react";
import {
  ActionsFormulaire,
  ChampZoneTexte,
  Formulaire,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { StatusBadge } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { DialoguePhoto } from "@/features/eleves/dialogue-photo";
import {
  DialogueAbandonner,
  DialogueChangerClasse,
  DialogueConfirmer,
  DialogueInscrire,
  DialogueSortie,
  Fenetre,
  type Sortie,
} from "@/features/eleves/dialogues-inscription";
import { DialogueInvitation } from "@/features/eleves/dialogues-tuteur";
import { LECTURES_ELEVES } from "@/features/eleves/donnees";
import { ONGLETS_FICHE_ELEVE } from "@/features/eleves/onglets-fiche";
import { PhotoEleve } from "@/features/eleves/photo-eleve";
import { ReperesEleve } from "@/features/eleves/reperes-eleve";
import type { Eleve } from "@/features/eleves/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { usePermissions } from "@/lib/session";

type Fenetres =
  | "inscrire"
  | "confirmer"
  | "abandonner"
  | "changer"
  | "archiver"
  | "restaurer"
  | "inviter"
  | "photo"
  | Sortie;

export function FicheEleve({ id }: { id: string }) {
  const lecture = useLecture<Eleve>(`/students/${id}`);
  return (
    <CorpsPage largeur="fiche">
      {lecture.data ? null : <EntetePage titre="Élève" />}
      <EtatLecture
        lecture={lecture}
        titreErreur="La fiche n'a pas pu être chargée."
      >
        {(eleve) => <Fiche eleve={eleve} />}
      </EtatLecture>
    </CorpsPage>
  );
}

function Fiche({ eleve }: { eleve: Eleve }) {
  const { peut, peutTout, souscrit } = usePermissions();
  const [fenetre, setFenetre] = React.useState<Fenetres | null>(null);
  const fermer = () => setFenetre(null);
  const inscription = eleve.current_enrollment;
  const preinscription = preinscriptionDe(eleve);
  const archive = eleve.status === "archived";

  const actionPrincipale =
    !inscription && !archive && peut("enrollment.create") ? (
      <Button
        onClick={() => setFenetre(preinscription ? "confirmer" : "inscrire")}
      >
        {preinscription ? "Confirmer l'inscription" : "Inscrire dans une classe"}
      </Button>
    ) : null;
  const modifier =
    !archive && peut("student.update") ? (
      <Button asChild variant={actionPrincipale ? "secondary" : "primary"}>
        <Link href={`/eleves/${eleve.id}/modifier`}>Modifier</Link>
      </Button>
    ) : null;

  return (
    <>
      <EntetePage
        titre={eleve.display_name}
        avant={
          <PhotoEleve
            id={eleve.id}
            nom={eleve.display_name}
            version={eleve.photo_version}
            taille="lg"
          />
        }
        contexte={
          // L'étiquette se détache seule : sans point médian, elle passe à la
          // ligne au téléphone sans laisser un point orphelin.
          <span className="flex flex-wrap items-center gap-x-3 gap-y-1.5">
            <span>
              {inscription ? (
                <>
                  <span className="font-semibold text-texte-1">
                    {inscription.class.display_name}
                  </span>
                  <span aria-hidden="true"> · </span>
                </>
              ) : preinscription ? (
                <>
                  <span>
                    Prévu en{" "}
                    <span className="font-semibold text-texte-1">
                      {preinscription.class.display_name}
                    </span>
                    , {preinscription.academic_year.name}
                  </span>
                  <span aria-hidden="true"> · </span>
                </>
              ) : null}
              <span className="whitespace-nowrap tabular">
                {eleve.matricule}
              </span>
            </span>
            <EtatEleve eleve={eleve} />
          </span>
        }
        actions={
          <>
            {modifier}
            {actionPrincipale}
            <MenuActions
              contour
              libelle={`Autres actions pour ${eleve.display_name}`}
              actions={[
                inscription &&
                  peut("enrollment.transfer") && {
                    libelle: "Changer de classe",
                    icone: ArrowLeftRight,
                    surChoix: () => setFenetre("changer"),
                  },
                inscription &&
                  peut("enrollment.transfer") && {
                    libelle: "Transférer vers une autre école",
                    icone: School,
                    surChoix: () => setFenetre("transfer"),
                  },
                inscription &&
                  peut("enrollment.update") && {
                    libelle: "Enregistrer un départ",
                    icone: LogOut,
                    surChoix: () => setFenetre("withdraw"),
                  },
                inscription &&
                  peut("enrollment.update") && {
                    libelle: "Terminer l'inscription",
                    icone: Flag,
                    surChoix: () => setFenetre("complete"),
                  },
                preinscription &&
                  peut("enrollment.update") && {
                    libelle: "Abandonner la préinscription",
                    icone: CircleX,
                    surChoix: () => setFenetre("abandonner"),
                  },
                !archive &&
                  peut("student.update") && {
                    libelle: eleve.photo_version
                      ? "Changer la photo"
                      : "Ajouter une photo",
                    icone: Camera,
                    surChoix: () => setFenetre("photo"),
                  },
                !archive &&
                  eleve.account?.status !== "active" &&
                  peutTout(["student.update", "user.create"]) && {
                    libelle:
                      eleve.account?.status === "invited"
                        ? "Renvoyer l'invitation à l'élève"
                        : "Inviter l'élève",
                    icone: Mail,
                    surChoix: () => setFenetre("inviter"),
                  },
                archive &&
                  peut("student.restore") && {
                    libelle: "Restaurer la fiche",
                    icone: ArchiveRestore,
                    surChoix: () => setFenetre("restaurer"),
                  },
                !archive &&
                  peut("student.archive") && {
                    libelle: "Archiver l'élève",
                    icone: Archive,
                    destructive: true,
                    surChoix: () => setFenetre("archiver"),
                  },
              ]}
            />
          </>
        }
      />
      {archive ? (
        <Alerte
          titre={`Fiche archivée${
            eleve.archived_at ? ` le ${formatDate(eleve.archived_at)}` : ""
          }`}
          action={
            peut("student.restore") ? (
              <Button
                variant="secondary"
                onClick={() => setFenetre("restaurer")}
              >
                Restaurer
              </Button>
            ) : undefined
          }
        >
          {eleve.archive_reason ? `Motif : ${eleve.archive_reason}. ` : ""}
          L&apos;historique reste consultable ; la fiche n&apos;est plus
          modifiable.
        </Alerte>
      ) : null}

      {archive ? null : <ReperesEleve eleve={eleve} />}

      <Onglets
        libelle="Sections de la fiche"
        onglets={ONGLETS_FICHE_ELEVE.filter(
          ({ permission, module }) =>
            (!permission || peut(permission)) && (!module || souscrit(module)),
        ).map(({ cle, libelle, rendu }) => ({
          cle,
          libelle,
          contenu: rendu(eleve),
        }))}
      />

      {fenetre === "inscrire" ? (
        <DialogueInscrire eleve={eleve} surFermeture={fermer} />
      ) : null}
      {fenetre === "confirmer" && preinscription ? (
        <DialogueConfirmer
          eleve={eleve}
          inscription={preinscription}
          surFermeture={fermer}
        />
      ) : null}
      {fenetre === "abandonner" && preinscription ? (
        <DialogueAbandonner
          eleve={eleve}
          inscription={preinscription}
          surFermeture={fermer}
        />
      ) : null}
      {fenetre === "changer" && inscription ? (
        <DialogueChangerClasse
          eleve={eleve}
          inscription={inscription}
          surFermeture={fermer}
        />
      ) : null}
      {(fenetre === "transfer" ||
        fenetre === "withdraw" ||
        fenetre === "complete") &&
      inscription ? (
        <DialogueSortie
          eleve={eleve}
          inscription={inscription}
          sortie={fenetre}
          surFermeture={fermer}
        />
      ) : null}
      {fenetre === "photo" ? (
        <DialoguePhoto eleve={eleve} surFermeture={fermer} />
      ) : null}
      {fenetre === "archiver" ? (
        <DialogueArchiver eleve={eleve} surFermeture={fermer} />
      ) : null}
      {fenetre === "restaurer" ? (
        <DialogueRestaurer eleve={eleve} surFermeture={fermer} />
      ) : null}
      {fenetre === "inviter" ? (
        <DialogueInvitation
          chemin={`/students/${eleve.id}/account`}
          nom={eleve.display_name}
          emailPropose={eleve.account?.email ?? eleve.email}
          description="L'élève recevra un lien pour créer son compte. Il verra ses notes publiées, ses présences et son emploi du temps."
          surFermeture={fermer}
        />
      ) : null}
    </>
  );
}

/**
 * Préinscription qui attend d'être confirmée ; au plus une par année. Celle qu'une
 * année close a laissée ne se confirme plus, et ne barre pas la suivante.
 */
const preinscriptionDe = (eleve: Eleve) =>
  eleve.enrollments.find(
    ({ status, academic_year: annee }) =>
      status === "draft" && ["planned", "active"].includes(annee.status),
  ) ?? null;

/** Une seule étiquette : ce qui empêche l'élève de suivre les cours d'abord. */
function EtatEleve({ eleve }: { eleve: Eleve }) {
  if (eleve.status === "archived") {
    return (
      <StatusBadge tone="neutral" icon={Archive}>
        Archivé
      </StatusBadge>
    );
  }
  if (eleve.status === "inactive") {
    return (
      <StatusBadge tone="neutral" icon={LogOut}>
        Parti
      </StatusBadge>
    );
  }
  if (!eleve.current_enrollment && preinscriptionDe(eleve)) {
    return (
      <StatusBadge tone="info" icon={Clock}>
        Préinscrit
      </StatusBadge>
    );
  }
  return eleve.current_enrollment ? (
    <StatusBadge tone="success" icon={CircleCheck}>
      Inscrit
    </StatusBadge>
  ) : (
    <StatusBadge tone="warning" icon={CircleAlert}>
      Sans classe
    </StatusBadge>
  );
}

const schemaArchivage = z.object({
  reason: texteRequis("Indiquez le motif de l'archivage.", 500),
});

function DialogueArchiver({
  eleve,
  surFermeture,
}: {
  eleve: Eleve;
  surFermeture: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaArchivage,
    valeurs: { reason: "" },
  });
  const archiver = useEcriture<z.output<typeof schemaArchivage>, Eleve>({
    chemin: `/students/${eleve.id}/archive`,
    invalide: LECTURES_ELEVES,
    succes: `${eleve.display_name} est archivé.`,
    apresSucces: surFermeture,
  });
  return (
    <Fenetre
      titre={`Archiver ${eleve.display_name}`}
      description="La fiche quitte les listes et les comptes liés perdent l'accès au dossier. Notes, bulletins et paiements sont conservés ; vous pourrez restaurer la fiche."
      surFermeture={surFermeture}
    >
      <Formulaire formulaire={formulaire} surEnvoi={archiver.mutateAsync}>
        <ChampZoneTexte nom="reason" libelle="Motif" lignes={2} />
        <ActionsFormulaire
          libelle="Archiver l'élève"
          libelleEnCours="Archivage…"
          surAnnulation={surFermeture}
        />
      </Formulaire>
    </Fenetre>
  );
}

function DialogueRestaurer({
  eleve,
  surFermeture,
}: {
  eleve: Eleve;
  surFermeture: () => void;
}) {
  const restaurer = useEcriture<void, Eleve>({
    chemin: `/students/${eleve.id}/restore`,
    invalide: LECTURES_ELEVES,
    succes: `${eleve.display_name} est restauré.`,
    apresSucces: surFermeture,
  });
  return (
    <ConfirmDialog
      open
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
      title={`Restaurer ${eleve.display_name} ?`}
      description="La fiche revient dans les listes et les tuteurs au lien vérifié retrouvent leur accès. L'élève devra être réinscrit dans une classe."
      confirmLabel="Restaurer la fiche"
      loading={restaurer.isPending}
      loadingLabel="Restauration…"
      error={restaurer.error?.message}
      onConfirm={() => restaurer.mutate()}
    />
  );
}
