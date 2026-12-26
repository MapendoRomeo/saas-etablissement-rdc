"use client";

/** Argent versé d'avance par les familles, pas encore affecté à une facture. */

import * as React from "react";
import { Banknote, Undo2 } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { MenuActions } from "@/components/patterns/menu-actions";
import { formatDate, formatMontant } from "@/lib/format";
import { usePermissions } from "@/lib/session";
import { DEVISES } from "@/features/cash/affichage";
import type { Avance, PageAvances } from "@/features/cash/types";
import { pluriel } from "@/features/finance/affichage";

export function ListeAvances() {
  const { peut } = usePermissions();
  const liste = useListe<Avance>("/finance/payments/credits", {
    filtres: ["currency"],
  });
  const page = liste.lecture.data as PageAvances | undefined;
  return (
    <div className="flex flex-col gap-4">
      {page && page.totals.length > 0 ? (
        <p className="text-headline text-texte-2" role="status">
          L&apos;école garde{" "}
          {page.totals.map((total, index) => (
            <React.Fragment key={total.currency}>
              {index > 0 ? " et " : ""}
              <span className="font-semibold text-texte-1 tabular">
                {formatMontant(total.remaining_minor, total.currency)}
              </span>{" "}
              pour {pluriel(total.student_count, "élève")}
            </React.Fragment>
          ))}
          .
        </p>
      ) : null}
      <TableauListe
        liste={liste}
        legende="Avances des familles"
        entite={{ singulier: "avance", pluriel: "avances" }}
        recherche="Rechercher un élève"
        filtres={[{ cle: "currency", libelle: "Devise", options: DEVISES }]}
        cle={(avance) => avance.id}
        href={(avance) => `/finances/paiements/${avance.payment.id}`}
        colonnes={[
          {
            cle: "student",
            titre: "Élève",
            triable: true,
            rendu: (avance) => (
              <span className="inline-flex items-center gap-3">
                <Initiales
                  nom={avance.student.display_name}
                  taille="sm"
                  className="max-md:hidden"
                />
                {avance.student.display_name}
              </span>
            ),
          },
          {
            cle: "class",
            titre: "Classe",
            mobile: "precision",
            rendu: (avance) => avance.class?.display_name ?? "Sans classe",
          },
          {
            cle: "payment",
            titre: "Paiement",
            secondaire: true,
            mobile: "masquee",
            className: "font-mono",
            rendu: (avance) => avance.payment.number,
          },
          {
            cle: "created_at",
            titre: "Depuis le",
            triable: true,
            mobile: "precision",
            rendu: (avance) => formatDate(avance.created_at),
          },
          {
            cle: "remaining",
            titre: "Reste à utiliser",
            triable: true,
            alignement: "droite",
            mobile: "valeur",
            rendu: (avance) => (
              <span className="flex flex-col items-end">
                {formatMontant(avance.remaining_minor, avance.currency)}
                {avance.remaining_minor < avance.amount_minor ? (
                  <span className="text-caption text-texte-2">
                    sur {formatMontant(avance.amount_minor, avance.currency)}
                  </span>
                ) : null}
              </span>
            ),
          },
        ]}
        actions={(avance) => (
          <MenuActions
            libelle={`Actions pour l'avance de ${avance.student.display_name}`}
            actions={[
              peut("payment.create") && {
                libelle: "Utiliser sur une facture",
                icone: Banknote,
                href: `/finances/paiements/nouveau?eleve=${avance.student.id}`,
              },
              {
                libelle: "Ouvrir le paiement d'origine",
                icone: Undo2,
                href: `/finances/paiements/${avance.payment.id}`,
              },
            ]}
          />
        )}
        vide={
          <EmptyState
            title="Aucune avance en attente."
            description="Quand une famille verse plus que ce qu'elle doit, le surplus attend ici sa prochaine facture."
          />
        }
      />
    </div>
  );
}
