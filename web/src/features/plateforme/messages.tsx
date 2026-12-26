"use client";

/**
 * Messages de la plateforme aux écoles (FR-SAAS-010) : une panne, une maintenance, une
 * nouveauté. La direction et le comptable le reçoivent dans l'application et par e-mail,
 * même si leur école est suspendue.
 */

import * as React from "react";
import { Plus, X } from "lucide-react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  Champ,
  ChampSegmente,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { EmptyState } from "@/components/patterns/empty-state";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { CorpsPage, EntetePage, ListeDefinitions } from "@/components/patterns/page";
import { SelecteurRecherche } from "@/components/patterns/selecteur-recherche";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  STATUTS_ABONNEMENT,
  pluriel,
  type EtablissementResume,
} from "@/features/abonnements/types";
import {
  CHEMIN_ECOLES,
  CHEMIN_MESSAGES,
  type MessagePlateforme,
} from "@/features/plateforme/donnees";
import { useEcriture, useInvalider } from "@/lib/api/requetes";
import { formatDateHeure } from "@/lib/format";

type Ecole = Pick<EtablissementResume, "id" | "name" | "code">;

const schema = z
  .object({
    title: z
      .string()
      .trim()
      .min(3, "Donnez un titre, en 3 caractères au moins.")
      .max(120, "120 caractères au maximum."),
    body: z
      .string()
      .trim()
      .min(5, "Écrivez le message, en 5 caractères au moins.")
      .max(1000, "1 000 caractères au maximum."),
    destinataires: z.enum(["toutes", "choix"]),
    ecoles: z.array(z.custom<Ecole>()),
  })
  .refine(({ destinataires, ecoles }) => destinataires === "toutes" || ecoles.length > 0, {
    path: ["ecoles"],
    message: "Choisissez au moins une école.",
  });

type Saisie = z.output<typeof schema>;

/** Plusieurs écoles, une recherche à la fois. */
function ChoixEcoles({
  choisies,
  surChangement,
  ...controle
}: {
  choisies: readonly Ecole[];
  surChangement: (ecoles: Ecole[]) => void;
  id?: string;
  "aria-describedby"?: string;
  "aria-invalid"?: true;
}) {
  return (
    <div className="flex flex-col gap-2">
      <SelecteurRecherche<Ecole>
        {...controle}
        // Vidé après chaque choix, pour chercher la suivante.
        key={choisies.length}
        chemin={CHEMIN_ECOLES}
        cleDe={(ecole) => ecole.id}
        libelleDe={(ecole) => ecole.name}
        detailDe={(ecole) => ecole.code}
        valeur={null}
        surChangement={(ecole) => {
          if (ecole && !choisies.some(({ id }) => id === ecole.id)) {
            surChangement([...choisies, { id: ecole.id, name: ecole.name, code: ecole.code }]);
          }
        }}
        invite="Ajouter une école"
        aucun="Aucune école de ce nom."
      />
      {choisies.length > 0 ? (
        <ul aria-label="Écoles choisies" className="flex flex-wrap gap-2">
          {choisies.map((ecole) => (
            <li
              key={ecole.id}
              className="inline-flex max-w-full items-center gap-1 rounded-full bg-selection py-1 pr-1 pl-3.5 text-small"
            >
              <span className="truncate">{ecole.name}</span>
              <Button
                variant="ghost"
                size="icone"
                aria-label={`Retirer ${ecole.name}`}
                onClick={() => surChangement(choisies.filter(({ id }) => id !== ecole.id))}
              >
                <X aria-hidden="true" className="size-4" />
              </Button>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}

function FormulaireMessage({
  surFin,
  surEnvoi,
}: {
  surFin: () => void;
  /** Reçoit le message, et combien d'écoles il lui reste à atteindre. */
  surEnvoi: (message: MessagePlateforme) => void;
}) {
  const formulaire = useFormulaire({
    schema,
    valeurs: { title: "", body: "", destinataires: "choix", ecoles: [] },
  });
  const destinataires = useWatch({ control: formulaire.control, name: "destinataires" });
  const invalider = useInvalider();
  const envoyer = useEcriture<Saisie, MessagePlateforme>({
    chemin: CHEMIN_MESSAGES,
    corps: ({ title, body, destinataires: cible, ecoles }) => ({
      title,
      body,
      ...(cible === "choix" ? { tenant_ids: ecoles.map(({ id }) => id) } : {}),
    }),
    idempotente: true,
    invalide: [CHEMIN_MESSAGES, "/platform/overview"],
    succes: (message) =>
      `Message envoyé à ${pluriel(message.school_count - message.pending_count, "école", "écoles")}${
        message.pending_count > 0 ? ` sur ${message.school_count}` : ""
      }.`,
    apresSucces: surEnvoi,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={async (saisie) => {
        try {
          await envoyer.mutateAsync(saisie);
        } catch (erreur) {
          // La réponse s'est perdue, le message est peut-être parti : la liste le montre,
          // avant que quelqu'un ne l'écrive une seconde fois.
          void invalider(CHEMIN_MESSAGES);
          throw erreur;
        }
      }}
      correspondances={{ tenant_ids: "ecoles" }}
    >
      <ChampTexte nom="title" libelle="Titre" maxLength={120} />
      <ChampZoneTexte
        nom="body"
        libelle="Message"
        lignes={5}
        maxLength={1000}
        aide="Dites ce qui se passe, jusqu'à quand, et ce que l'école doit faire."
      />
      <ChampSegmente
        nom="destinataires"
        libelle="Envoyer à"
        segments={[
          { valeur: "choix", libelle: "Quelques écoles" },
          { valeur: "toutes", libelle: "Toutes les écoles" },
        ]}
      />
      {destinataires === "choix" ? (
        <Champ nom="ecoles" libelle="Écoles">
          {({ value, onChange, id, ...aria }) => (
            <ChoixEcoles
              id={id}
              aria-describedby={aria["aria-describedby"]}
              aria-invalid={aria["aria-invalid"]}
              choisies={value as unknown as Ecole[]}
              surChangement={onChange}
            />
          )}
        </Champ>
      ) : (
        <Alerte ton="attention" titre="Ce message part à toutes les écoles.">
          Ouvertes ou suspendues. Il ne se reprend pas.
        </Alerte>
      )}
      <ActionsFormulaire libelle="Envoyer le message" surAnnulation={surFin} />
    </Formulaire>
  );
}

function destinataires(message: MessagePlateforme): string {
  return message.to_all
    ? `Toutes (${message.school_count})`
    : pluriel(message.school_count, "école", "écoles");
}

/** Où en est l'envoi : tout le monde l'a, ou non, et pourquoi. */
function Remise({ message }: { message: MessagePlateforme }) {
  if (message.pending_count > 0) {
    return (
      <Statut ton="warning" icone={STATUTS_ABONNEMENT.past_due.icone}>
        {pluriel(message.pending_count, "école non atteinte", "écoles non atteintes")}
      </Statut>
    );
  }
  return pluriel(message.recipient_count, "personne prévenue", "personnes prévenues");
}

function Detail({
  message,
  surReprise,
}: {
  message: MessagePlateforme;
  /** Reçoit le message tel qu'il est après une reprise de l'envoi. */
  surReprise: (message: MessagePlateforme) => void;
}) {
  const reprendre = useEcriture<void, MessagePlateforme>({
    chemin: `${CHEMIN_MESSAGES}/${message.id}/resume`,
    corps: () => undefined,
    invalide: [CHEMIN_MESSAGES],
    succes: (repris) =>
      repris.pending_count === 0 ? "Envoi terminé." : "Envoi repris, encore incomplet.",
    apresSucces: surReprise,
  });
  return (
    <div className="flex flex-col gap-6">
      <p className="text-body whitespace-pre-line">{message.body}</p>
      <ListeDefinitions
        elements={[
          { libelle: "Envoyé le", valeur: formatDateHeure(message.created_at) },
          { libelle: "Par", valeur: message.sent_by },
          {
            libelle: "Écoles",
            valeur: message.to_all
              ? `Toutes celles qui étaient ouvertes ou suspendues (${message.school_count})`
              : message.schools.map(({ name }) => name).join(", "),
          },
          { libelle: "Remise", valeur: <Remise message={message} /> },
        ]}
      />
      {message.without_recipient > 0 ? (
        <Alerte
          ton="attention"
          titre={`${pluriel(message.without_recipient, "école n'a", "écoles n'ont")} encore personne à prévenir.`}
        >
          Leur premier administrateur n&apos;a pas accepté son invitation.
        </Alerte>
      ) : null}
      {message.pending_count > 0 ? (
        <Alerte
          ton="attention"
          titre={`L'envoi s'est arrêté avant ${pluriel(message.pending_count, "école", "écoles")}.`}
          action={
            <Button
              loading={reprendre.isPending}
              loadingText="Envoi…"
              onClick={() => reprendre.mutate()}
            >
              Terminer l&apos;envoi
            </Button>
          }
        >
          Celles qui l&apos;ont déjà reçu ne le recevront pas deux fois.
        </Alerte>
      ) : null}
      {reprendre.error ? (
        <AlerteErreur
          titre={reprendre.error.message}
          requestId={reprendre.error.requestId}
        />
      ) : null}
    </div>
  );
}

export function EcranMessages() {
  const [ecriture, setEcriture] = React.useState(false);
  const [lu, setLu] = React.useState<MessagePlateforme | null>(null);
  const liste = useListe<MessagePlateforme>(CHEMIN_MESSAGES);
  const ecrire = (
    <Button onClick={() => setEcriture(true)}>
      <Plus aria-hidden="true" className="size-4.5" />
      Écrire aux écoles
    </Button>
  );
  const aucun = liste.lecture.data?.total === 0;
  return (
    <CorpsPage>
      <EntetePage
        titre="Messages aux écoles"
        contexte="Une panne, une maintenance, une nouveauté : la direction et le comptable de l'école le lisent dans l'application et par e-mail."
        actions={liste.lecture.data && !aucun ? ecrire : null}
      />
      <TableauListe
        liste={liste}
        legende="Messages envoyés aux écoles"
        entite={{ singulier: "message", pluriel: "messages" }}
        cle={(message) => message.id}
        colonnes={[
          {
            cle: "title",
            titre: "Message",
            rendu: (message) => (
              <button
                type="button"
                onClick={() => setLu(message)}
                className="text-left font-medium hover:underline"
              >
                {message.title}
              </button>
            ),
          },
          { cle: "ecoles", titre: "Écoles", rendu: destinataires },
          {
            cle: "remise",
            titre: "Remise",
            rendu: (message) => <Remise message={message} />,
          },
          {
            cle: "sent_by",
            titre: "Envoyé par",
            mobile: "precision",
            rendu: (message) => message.sent_by,
          },
          {
            cle: "created_at",
            titre: "Date",
            mobile: "valeur",
            rendu: (message) => formatDateHeure(message.created_at),
          },
        ]}
        vide={
          <EmptyState
            title="Aucun message n'a encore été envoyé."
            description="Prévenez les écoles avant une maintenance, ou dès qu'un service est en panne."
            action={ecrire}
          />
        }
      />
      <Sheet open={ecriture} onOpenChange={setEcriture}>
        <SheetContent
          titre="Écrire aux écoles"
          description="La direction et le comptable de chaque école reçoivent ce message."
        >
          <FormulaireMessage
            surFin={() => setEcriture(false)}
            surEnvoi={(message) => {
              setEcriture(false);
              // Des écoles ne l'ont pas reçu : son détail le dit et termine l'envoi.
              if (message.pending_count > 0) setLu(message);
            }}
          />
        </SheetContent>
      </Sheet>
      <Sheet open={lu !== null} onOpenChange={(ouvert) => !ouvert && setLu(null)}>
        <SheetContent titre={lu?.title ?? ""}>
          {lu ? <Detail message={lu} surReprise={setLu} /> : null}
        </SheetContent>
      </Sheet>
    </CorpsPage>
  );
}
