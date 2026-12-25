"use client";

/** Argent du jour : encaissements par mode, caisses ouvertes, taux en vigueur. */

import { TriangleAlert } from "lucide-react";
import { LigneListe, ListeGroupee } from "@/components/patterns/liste-groupee";
import { SectionPage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { formatEntier } from "@/features/reporting/affichage";
import { lienSur } from "@/features/reporting/liens";
import type { CaisseDuJour } from "@/features/reporting/types";
import {
  formatDate,
  formatDateHeure,
  formatDecimal,
  formatMontant,
} from "@/lib/format";

export function CaisseJour({ caisse }: { caisse: CaisseDuJour }) {
  const { by_method: modes, sessions, exchange_rate: taux } = caisse;
  return (
    <div className="grid gap-x-14 gap-y-9 lg:grid-cols-[minmax(0,7fr)_minmax(0,5fr)]">
      <SectionPage
        titre="Encaissements du jour"
        aide={
          taux
            ? `1 ${taux.from} = ${formatDecimal(taux.rate)} ${taux.to}, taux en vigueur depuis le ${formatDate(taux.effective_at)}`
            : "Aucun taux de change validé : un paiement en francs ne peut pas être converti."
        }
      >
        {modes.length === 0 ? (
          <p className="text-small text-texte-2">
            Aucun paiement enregistré aujourd&apos;hui.
          </p>
        ) : (
          <Tableau
            legende="Encaissements du jour par mode de paiement"
            dense
            lignes={modes}
            cle={(mode) => `${mode.method}-${mode.currency}-${mode.base_currency}`}
            colonnes={[
              { cle: "method", titre: "Mode", rendu: (m) => m.method },
              {
                cle: "count",
                titre: "Paiements",
                alignement: "droite",
                rendu: (m) => (
                  <>
                    {formatEntier(m.count)}
                    <span className="md:hidden">
                      {m.count > 1 ? " paiements" : " paiement"}
                    </span>
                  </>
                ),
              },
              {
                cle: "amount",
                titre: "Encaissé",
                alignement: "droite",
                mobile: "valeur",
                rendu: (m) => formatMontant(m.amount_minor, m.currency),
              },
              {
                cle: "equivalent",
                titre: "Équivalent figé",
                alignement: "droite",
                mobile: "masquee",
                rendu: (m) =>
                  formatMontant(m.base_amount_minor, m.base_currency),
              },
            ]}
          />
        )}
      </SectionPage>
      <ListeGroupee
        titre="Caisses ouvertes"
        aide={sessions.length === 0 ? "Aucune caisse n'est ouverte." : undefined}
      >
        {sessions.map((session) => (
          <LigneListe
            key={session.id}
            titre={`${session.register} · ${session.currency}`}
            detail={`Ouverte ${session.cashier ? `par ${session.cashier} ` : ""}le ${formatDateHeure(session.opened_at)}`}
            valeur={
              session.overdue ? (
                <Statut ton="warning" icone={TriangleAlert}>
                  À clôturer
                </Statut>
              ) : undefined
            }
            href={lienSur("/finances/caisse")}
          />
        ))}
      </ListeGroupee>
    </div>
  );
}
