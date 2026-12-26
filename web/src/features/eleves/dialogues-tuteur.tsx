"use client";

/** Rattacher, corriger, vérifier, inviter ou retirer un tuteur. */

import * as React from "react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampCase,
  ChampChoix,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  choixRequis,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { ChampsTuteur } from "@/features/eleves/champs-tuteur";
import { DialogueDoublons } from "@/features/eleves/dialogue-doublons";
import { Fenetre } from "@/features/eleves/dialogues-inscription";
import { LECTURES_ELEVES } from "@/features/eleves/donnees";
import {
  LIBELLES_GENRE,
  LIBELLES_RELATION,
  enOptions,
} from "@/features/eleves/libelles";
import {
  LIEN_VIDE,
  lienPourApi,
  schemaLien,
  schemaTuteur,
  valeursTuteur,
} from "@/features/eleves/schemas";
import type {
  DoublonsProbables,
  LienTuteur,
  Tuteur,
} from "@/features/eleves/types";
import { ErreurApi, useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";

/** Ajoute un tuteur, existant ou nouveau, à un élève. */
export function PanneauAjoutTuteur({
  eleve,
  premier,
  surFermeture,
}: {
  eleve: { id: string; display_name: string };
  /** Premier tuteur : il est forcément le principal. */
  premier: boolean;
  surFermeture: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaLien,
    valeurs: { ...LIEN_VIDE, is_primary: premier },
  });
  const [doublons, setDoublons] = React.useState<DoublonsProbables | null>(null);
  const [reprise, setReprise] = React.useState<Tuteur | null>(null);
  const confirme = React.useRef(false);
  const refFormulaire = React.useRef<HTMLFormElement>(null);
  const ajouter = useEcriture<Record<string, unknown>, LienTuteur>({
    chemin: `/students/${eleve.id}/guardians`,
    invalide: LECTURES_ELEVES,
    succes: (lien) =>
      `${lien.person.display_name} est ajouté. Le lien reste à vérifier.`,
    apresSucces: surFermeture,
  });
  async function envoyer(lien: z.output<typeof schemaLien>) {
    try {
      await ajouter.mutateAsync({
        ...lienPourApi(lien),
        confirm_duplicate: confirme.current,
      });
    } catch (erreur) {
      if (erreur instanceof ErreurApi && erreur.code === "POSSIBLE_DUPLICATE") {
        setDoublons(erreur.data as DoublonsProbables);
        return;
      }
      throw erreur;
    } finally {
      confirme.current = false;
    }
  }
  return (
    <Sheet
      open
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
    >
      <SheetContent
        titre="Ajouter un tuteur"
        description={`Pour ${eleve.display_name}`}
      >
        <Formulaire
          formulaire={formulaire}
          surEnvoi={envoyer}
          ref={refFormulaire}
        >
          <ChampsTuteur key={reprise?.id ?? "saisie"} existant={reprise} />
          {premier ? null : (
            <ChampCase
              nom="is_primary"
              libelle="Tuteur principal"
              aide="Remplace le tuteur principal actuel."
            />
          )}
          <ActionsFormulaire
            libelle="Ajouter le tuteur"
            surAnnulation={surFermeture}
          />
        </Formulaire>
        <DialogueDoublons
          doublons={doublons}
          libelleConfirmation="Créer une nouvelle fiche"
          surAnnulation={() => setDoublons(null)}
          surConfirmation={() => {
            confirme.current = true;
            setDoublons(null);
            refFormulaire.current?.requestSubmit();
          }}
          surReutilisation={(_, tuteur) => {
            formulaire.setValue("guardian_id", tuteur.id, {
              shouldDirty: true,
            });
            setReprise(tuteur);
            setDoublons(null);
          }}
        />
      </SheetContent>
    </Sheet>
  );
}

/** Coordonnées d'un tuteur ; elles valent pour tous ses enfants. */
export function PanneauCoordonnees({
  tuteurId,
  surFermeture,
}: {
  tuteurId: string;
  surFermeture: () => void;
}) {
  const lecture = useLecture<Tuteur>(`/guardians/${tuteurId}`, {
    fraicheur: 0,
  });
  return (
    <Sheet
      open
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
    >
      <SheetContent titre="Modifier les coordonnées">
        <EtatLecture
          lecture={lecture}
          chargement={<SkeletonTable rows={5} columns={2} />}
          titreErreur="La fiche du tuteur n'a pas pu être chargée."
        >
          {(tuteur) => (
            // Une version plus récente repart d'un formulaire à jour.
            <FormulaireCoordonnees
              key={tuteur.version}
              tuteur={tuteur}
              surFermeture={surFermeture}
              surRechargement={() => void lecture.refetch()}
            />
          )}
        </EtatLecture>
      </SheetContent>
    </Sheet>
  );
}

function FormulaireCoordonnees({
  tuteur,
  surFermeture,
  surRechargement,
}: {
  tuteur: Tuteur;
  surFermeture: () => void;
  surRechargement: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaTuteur,
    valeurs: valeursTuteur(tuteur),
  });
  const enregistrer = useEcriture<z.output<typeof schemaTuteur>, Tuteur>({
    methode: "PUT",
    chemin: `/guardians/${tuteur.id}`,
    corps: (saisie) => ({ ...saisie, version: tuteur.version }),
    invalide: LECTURES_ELEVES,
    succes: "Coordonnées enregistrées.",
    apresSucces: surFermeture,
  });
  const autres = tuteur.children.length;
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      {enregistrer.error?.code === "VERSION_CONFLICT" ? (
        <RechargerVersion surRechargement={surRechargement} />
      ) : null}
      {autres > 1 ? (
        <p className="text-small text-texte-2">
          Cette fiche est partagée par {autres} élèves.
        </p>
      ) : null}
      <RangeeChamps>
        <ChampTexte nom="last_name" libelle="Nom" />
        <ChampTexte nom="middle_name" libelle="Post-nom" facultatif />
      </RangeeChamps>
      <RangeeChamps>
        <ChampTexte nom="first_name" libelle="Prénom" />
        <ChampChoix
          nom="gender"
          libelle="Sexe"
          options={enOptions(LIBELLES_GENRE)}
          optionVide="Non précisé"
          invite="Non précisé"
          facultatif
        />
      </RangeeChamps>
      <RangeeChamps>
        <ChampTexte
          nom="phone"
          libelle="Téléphone"
          type="tel"
          inputMode="tel"
          facultatif
        />
        <ChampTexte
          nom="email"
          libelle="E-mail de contact"
          type="email"
          inputMode="email"
          facultatif
        />
      </RangeeChamps>
      <ChampTexte nom="address" libelle="Adresse" facultatif />
      <ChampTexte nom="occupation" libelle="Profession" facultatif />
      <ActionsFormulaire
        libelle="Enregistrer les coordonnées"
        surAnnulation={surFermeture}
      />
    </Formulaire>
  );
}

/** Proposé quand quelqu'un d'autre a modifié la même fiche. */
export function RechargerVersion({
  surRechargement,
}: {
  surRechargement: () => void;
}) {
  return (
    <button
      type="button"
      onClick={surRechargement}
      className="self-start text-small font-medium text-action underline-offset-4 hover:underline"
    >
      Recharger la version à jour
    </button>
  );
}

const schemaRelation = z.object({
  relationship_type: choixRequis("Indiquez le lien avec l'élève."),
  is_primary: z.boolean(),
  is_legal: z.boolean(),
});

/** Lien de parenté et rôle du tuteur auprès de cet élève. */
export function DialogueLien({
  lien,
  surFermeture,
}: {
  lien: LienTuteur;
  surFermeture: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaRelation,
    valeurs: {
      relationship_type: lien.relationship_type,
      is_primary: lien.is_primary,
      is_legal: lien.is_legal,
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaRelation>>({
    methode: "PUT",
    chemin: `/guardians/links/${lien.link_id}`,
    invalide: LECTURES_ELEVES,
    succes: "Lien enregistré.",
    apresSucces: surFermeture,
  });
  return (
    <Fenetre
      titre={`Lien avec ${lien.person.display_name}`}
      surFermeture={surFermeture}
    >
      <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
        <ChampChoix
          nom="relationship_type"
          libelle="Lien avec l'élève"
          options={enOptions(LIBELLES_RELATION)}
        />
        {lien.is_primary ? (
          <p className="text-small text-texte-2">
            Tuteur principal. Pour en changer, désignez un autre tuteur.
          </p>
        ) : (
          <ChampCase
            nom="is_primary"
            libelle="Tuteur principal"
            aide="Remplace le tuteur principal actuel."
          />
        )}
        <ChampCase nom="is_legal" libelle="Responsable légal" />
        <ActionsFormulaire
          libelle="Enregistrer le lien"
          surAnnulation={surFermeture}
        />
      </Formulaire>
    </Fenetre>
  );
}

type LienCible = {
  link_id: string;
  tuteur: string;
  eleve: string;
  relation: string;
};

/** L'établissement atteste le lien : le tuteur pourra lire le dossier. */
export function DialogueVerification({
  lien,
  compteActif,
  surFermeture,
}: {
  lien: LienCible;
  compteActif: boolean;
  surFermeture: () => void;
}) {
  const verifier = useEcriture<void>({
    chemin: `/guardians/links/${lien.link_id}/verify`,
    invalide: LECTURES_ELEVES,
    succes: "Lien vérifié.",
    apresSucces: surFermeture,
  });
  return (
    <ConfirmDialog
      open
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
      title={`Confirmer le lien de ${lien.tuteur} ?`}
      description={
        <>
          <p>
            Vous attestez avoir contrôlé que {lien.tuteur} (
            {lien.relation.toLowerCase()}) est bien responsable de {lien.eleve}.
          </p>
          <p>
            {compteActif
              ? "Son compte est actif : il accédera aussitôt aux notes publiées, aux présences et aux frais de l'élève."
              : "Vous pourrez ensuite lui envoyer une invitation pour suivre l'élève."}
          </p>
        </>
      }
      confirmLabel="Confirmer le lien"
      loading={verifier.isPending}
      loadingLabel="Vérification…"
      error={verifier.error?.message}
      onConfirm={() => verifier.mutate()}
    />
  );
}

/** Retire le tuteur ; l'historique du lien est conservé. */
export function DialogueRetrait({
  lien,
  compteActif,
  surFermeture,
}: {
  lien: LienCible;
  compteActif: boolean;
  surFermeture: () => void;
}) {
  const retirer = useEcriture<void>({
    methode: "DELETE",
    chemin: `/guardians/links/${lien.link_id}`,
    invalide: LECTURES_ELEVES,
    succes: `${lien.tuteur} n'est plus tuteur de ${lien.eleve}.`,
    apresSucces: surFermeture,
  });
  return (
    <ConfirmDialog
      open
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
      title={`Retirer ${lien.tuteur} ?`}
      description={
        <p>
          {lien.tuteur} ne sera plus contacté pour {lien.eleve}
          {compteActif
            ? " et perdra immédiatement l'accès à son dossier."
            : "."}{" "}
          Vous pourrez l&apos;ajouter de nouveau.
        </p>
      }
      variant="destructive"
      confirmLabel="Retirer le tuteur"
      loading={retirer.isPending}
      loadingLabel="Retrait…"
      error={retirer.error?.message}
      onConfirm={() => retirer.mutate()}
    />
  );
}

const schemaInvitation = z.object({
  email: texteRequis("Indiquez l'adresse e-mail à inviter.", 254).refine(
    (adresse) => z.email().safeParse(adresse).success,
    "Indiquez une adresse e-mail valide.",
  ),
});

type ReponseAcces = {
  status: "invited" | "linked";
  email?: string;
  expires_at?: string;
  email_sent?: boolean;
};

/**
 * Invite un tuteur ou un élève à créer son compte. Si l'adresse est celle d'un
 * membre de l'établissement (un enseignant parent d'élève), l'API demande de
 * confirmer qu'il s'agit de la même personne, puis rattache son compte.
 */
export function DialogueInvitation({
  chemin,
  nom,
  emailPropose,
  description,
  surFermeture,
}: {
  /** `/guardians/{id}/account` ou `/students/{id}/account`. */
  chemin: string;
  nom: string;
  emailPropose: string | null;
  description: string;
  surFermeture: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaInvitation,
    valeurs: { email: emailPropose ?? "" },
  });
  const [membre, setMembre] = React.useState<{
    email: string;
    message: string;
  } | null>(null);
  const [echecEnvoi, setEchecEnvoi] = React.useState(false);
  const inviter = useEcriture<
    { email: string; confirm_existing: boolean },
    ReponseAcces
  >({
    chemin,
    invalide: LECTURES_ELEVES,
    succes: (reponse) =>
      reponse.status === "linked"
        ? `Le compte de ${nom} est rattaché.`
        : `Invitation créée pour ${nom}, valable jusqu'au ${formatDate(reponse.expires_at ?? new Date())}.`,
    apresSucces: (reponse) => {
      if (reponse.status === "invited" && reponse.email_sent === false) {
        setEchecEnvoi(true);
      } else {
        surFermeture();
      }
    },
  });
  const email = formulaire.watch("email").trim().toLowerCase();
  const aConfirmer = membre !== null && membre.email === email;
  async function envoyer(saisie: z.output<typeof schemaInvitation>) {
    try {
      await inviter.mutateAsync({ ...saisie, confirm_existing: aConfirmer });
    } catch (erreur) {
      if (erreur instanceof ErreurApi && erreur.code === "ACCOUNT_IS_MEMBER") {
        setMembre({ email, message: erreur.message });
        return;
      }
      throw erreur;
    }
  }
  return (
    <Fenetre
      titre={`Inviter ${nom}`}
      description={description}
      surFermeture={surFermeture}
    >
      {echecEnvoi ? (
        <AlerteErreur
          titre="L'invitation est créée, mais l'e-mail n'est pas parti."
          details={[
            "Vérifiez l'adresse, puis renvoyez l'invitation : la précédente sera annulée.",
          ]}
        />
      ) : null}
      <Formulaire formulaire={formulaire} surEnvoi={envoyer}>
        <ChampTexte
          nom="email"
          libelle="Adresse e-mail personnelle"
          type="email"
          inputMode="email"
          aide="Une adresse par personne : elle servira à se connecter."
        />
        {aConfirmer ? (
          <Alerte ton="attention" titre="Adresse déjà connue">
            {membre.message}
          </Alerte>
        ) : null}
        <ActionsFormulaire
          libelle={
            aConfirmer ? "C'est la même personne" : "Envoyer l'invitation"
          }
          libelleEnCours="Envoi…"
          surAnnulation={surFermeture}
        />
      </Formulaire>
    </Fenetre>
  );
}
