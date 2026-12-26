"use client";

/** Demandes d'inscription à traiter par la plateforme (FR-SAAS-002, UX-PLT-03). */

import {
  CircleCheck,
  CirclePause,
  CircleX,
  Copy,
  Inbox,
  MessageSquareReply,
  type LucideIcon,
} from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Statut, type StatusTone } from "@/components/patterns/status-badge";
import { SOUS_LE_NOM } from "@/components/patterns/tableau";
import {
  CHEMIN_DEMANDES,
  type Demande,
  type StatutDemande,
} from "@/features/demandes/donnees";
import { formatDate, formatNombre } from "@/lib/format";

export const STATUTS_DEMANDE: Record<
  StatutDemande,
  { libelle: string; ton: StatusTone; icone: LucideIcon }
> = {
  received: { libelle: "À traiter", ton: "info", icone: Inbox },
  on_hold: { libelle: "En attente", ton: "warning", icone: CirclePause },
  accepted: { libelle: "Acceptée", ton: "success", icone: CircleCheck },
  refused: { libelle: "Refusée", ton: "neutral", icone: CircleX },
};

export function EcranDemandes() {
  const liste = useListe<Demande>(CHEMIN_DEMANDES, { filtres: ["status"] });
  return (
    <CorpsPage>
      <EntetePage
        titre="Demandes d'inscription"
        contexte="Les écoles qui demandent à rejoindre la plateforme."
      />
      <TableauListe
        liste={liste}
        legende="Demandes d'inscription"
        entite={{ singulier: "demande", pluriel: "demandes" }}
        recherche="École, ville, nom ou référence"
        className={SOUS_LE_NOM}
        filtres={[
          {
            cle: "status",
            libelle: "Statut",
            options: Object.entries(STATUTS_DEMANDE).map(
              ([valeur, { libelle }]) => ({ valeur, libelle }),
            ),
          },
        ]}
        cle={(demande) => demande.id}
        href={(demande) => `/plateforme/demandes/${demande.id}`}
        colonnes={[
          {
            cle: "school_name",
            titre: "École",
            triable: true,
            rendu: (demande) => (
              <span className="flex items-center gap-3">
                <Initiales nom={demande.school_name} />
                <span className="flex min-w-0 flex-col">
                  <span className="font-semibold break-words text-texte-1">
                    {demande.school_name}
                  </span>
                  {demande.possible_duplicates.length > 0 ? (
                    <span className="inline-flex items-center gap-1 text-caption text-alerte">
                      <Copy aria-hidden="true" className="size-3.5" />
                      Doublon probable
                    </span>
                  ) : null}
                  {demande.status === "received" && demande.exchanges.length > 0 ? (
                    <span className="inline-flex items-center gap-1 text-caption text-info">
                      <MessageSquareReply aria-hidden="true" className="size-3.5" />
                      A répondu
                    </span>
                  ) : null}
                </span>
              </span>
            ),
          },
          {
            cle: "city",
            titre: "Ville",
            triable: true,
            rendu: (demande) => `${demande.city}, ${demande.province}`,
          },
          {
            cle: "contact_name",
            titre: "Responsable",
            secondaire: true,
            mobile: "masquee",
            rendu: (demande) => demande.contact_name,
          },
          {
            cle: "student_estimate",
            titre: "Élèves",
            triable: true,
            alignement: "droite",
            secondaire: true,
            mobile: "masquee",
            rendu: (demande) => formatNombre(demande.student_estimate),
          },
          {
            cle: "submitted_at",
            titre: "Reçue le",
            triable: true,
            className: "whitespace-nowrap",
            mobile: "precision",
            rendu: (demande) => formatDate(demande.submitted_at),
          },
          {
            cle: "status",
            titre: "Statut",
            triable: true,
            mobile: "valeur",
            rendu: (demande) => {
              const { libelle, ton, icone } = STATUTS_DEMANDE[demande.status];
              return (
                <Statut ton={ton} icone={icone}>
                  {libelle}
                </Statut>
              );
            },
          },
        ]}
        vide={
          <EmptyState
            title="Aucune demande d'inscription."
            description="Une école en dépose une depuis la page de connexion, « Inscrire mon école »."
          />
        }
      />
    </CorpsPage>
  );
}
