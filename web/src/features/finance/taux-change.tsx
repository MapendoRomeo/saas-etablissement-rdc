"use client";

/**
 * Taux de change (US-13-10) : saisie, puis validation. Un taux validé ne se
 * modifie plus ; on en saisit un autre avec une nouvelle date d'effet.
 */

import * as React from "react";
import { Clock3, Plus } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampDate,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  dateRequise,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { TableauListe, useListe } from "@/components/patterns/liste";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
  SectionPage,
} from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import {
  aujourdhui,
  formatDate,
  formatDateHeure,
  formatDecimal,
  formatTime,
  parseLocalizedNumber,
} from "@/lib/format";
import { usePermissions } from "@/lib/session";
import { formatTaux, phraseTaux } from "@/features/finance/affichage";
import type { TauxChange, TauxEnVigueur } from "@/features/finance/types";

const CHEMIN = "/finance/exchange-rates";
/** Au-delà, une faute de frappe est plus probable qu'un mouvement réel. */
const ECART_INHABITUEL = 0.1;

const schema = z.object({
  rate: z
    .string()
    .refine((saisie) => {
      const valeur = parseLocalizedNumber(saisie);
      return valeur !== null && valeur > 0;
    }, "Indiquez combien de francs vaut 1 dollar.")
    .transform((saisie) => saisie.replace(/\s/g, "").replace(",", ".")),
  jour: dateRequise("Indiquez la date d'effet."),
  heure: z.string().regex(/^\d{2}:\d{2}$/, "Indiquez l'heure d'effet."),
  source: texteRequis("Indiquez d'où vient ce taux.", 120),
});

/** Kinshasa est à UTC+1 toute l'année : pas d'heure d'été à gérer. */
const versInstant = (jour: string, heure: string) => `${jour}T${heure}:00+01:00`;

const jourKinshasa = (instant: string) =>
  new Intl.DateTimeFormat("en-CA", { timeZone: "Africa/Kinshasa" }).format(
    new Date(instant),
  );

function ecart(nouveau: number, actuel: string | null | undefined) {
  const reference = Number(actuel);
  return reference > 0 ? nouveau / reference - 1 : null;
}

function EcartTaux({
  taux,
  actuel,
}: {
  taux: number | null;
  actuel: string | null | undefined;
}) {
  const variation = taux === null ? null : ecart(taux, actuel);
  if (variation === null || !actuel || Math.abs(variation) < ECART_INHABITUEL) {
    return null;
  }
  return (
    <Alerte ton="attention" titre="Écart inhabituel">
      Ce taux s&apos;écarte de {formatDecimal(Math.abs(variation) * 100, 1)} %
      du taux en vigueur ({formatTaux(actuel)}). Vérifiez la saisie.
    </Alerte>
  );
}

function FormulaireTaux({
  taux,
  actuel,
  surFin,
}: {
  taux: TauxChange | null;
  actuel: string | null | undefined;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema,
    valeurs: taux
      ? {
          rate: formatDecimal(taux.rate, 8).replace(/\s/g, ""),
          jour: jourKinshasa(taux.effective_at),
          heure: formatTime(taux.effective_at),
          source: taux.source,
        }
      : {
          rate: "",
          jour: aujourdhui(),
          heure: formatTime(new Date()),
          source: "",
        },
  });
  const enregistrer = useEcriture<z.output<typeof schema>, TauxChange>({
    methode: taux ? "PUT" : "POST",
    chemin: taux ? `${CHEMIN}/${taux.id}` : CHEMIN,
    corps: ({ rate, jour, heure, source }) => ({
      from_currency: "USD",
      to_currency: "CDF",
      rate,
      effective_at: versInstant(jour, heure),
      source,
      version: taux?.version,
    }),
    invalide: ["/finance/exchange-rates", "/finance/balances"],
    succes: "Taux enregistré. Validez-le pour qu'il s'applique.",
    apresSucces: surFin,
  });
  const saisi = parseLocalizedNumber(formulaire.watch("rate"));
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={enregistrer.mutateAsync}
      correspondances={{ effective_at: "jour" }}
    >
      <ChampTexte
        nom="rate"
        libelle="Francs congolais pour 1 dollar"
        inputMode="decimal"
        placeholder="2850"
      />
      <EcartTaux taux={saisi} actuel={actuel} />
      <RangeeChamps>
        <ChampDate nom="jour" libelle="Date d'effet" />
        <ChampTexte nom="heure" libelle="Heure" type="time" />
      </RangeeChamps>
      <ChampTexte
        nom="source"
        libelle="Source"
        aide="Par exemple : Banque centrale du Congo, bureau de change."
        maxLength={120}
      />
      <ActionsFormulaire
        libelle="Enregistrer le taux"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

/**
 * Un taux vaut jusqu'au suivant : la courbe avance en marches, à l'échelle du
 * temps. Le tableau en dessous donne les valeurs exactes.
 */
function CourbeTaux({ taux }: { taux: readonly TauxChange[] }) {
  // Un brouillon ou un taux à venir n'a jamais servi.
  const points = taux
    .filter((t) => t.status !== "draft")
    .map((t) => ({ instant: Date.parse(t.effective_at), valeur: Number(t.rate) }))
    .sort((a, b) => a.instant - b.instant);
  const [premier] = points;
  const dernier = points.at(-1);
  if (!premier || !dernier || points.length < 2) return null;
  const valeurs = points.map((p) => p.valeur);
  const bas = Math.min(...valeurs);
  const haut = Math.max(...valeurs);
  const x = (instant: number) =>
    ((instant - premier.instant) / (dernier.instant - premier.instant || 1)) * 92;
  const y = (valeur: number) => 88 - ((valeur - bas) / (haut - bas || 1)) * 76;
  // La dernière marche se prolonge : c'est le taux d'aujourd'hui.
  const trace = `${points
    .map((p, rang) =>
      rang === 0
        ? `M0 ${y(p.valeur)}`
        : `H${x(p.instant)} V${y(p.valeur)}`,
    )
    .join(" ")} H100`;
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <svg
        viewBox="0 0 100 100"
        preserveAspectRatio="none"
        role="img"
        aria-label={`De ${formatTaux(String(premier.valeur))} le ${formatDate(new Date(premier.instant))} à ${formatTaux(String(dernier.valeur))} le ${formatDate(new Date(dernier.instant))}`}
        className="h-36 w-full origin-left animate-avance"
      >
        <path d={`${trace} V100 H0 Z`} fill="currentColor" className="opacity-15" />
        <path
          d={trace}
          fill="none"
          stroke="currentColor"
          strokeWidth={3}
          strokeLinejoin="round"
          vectorEffect="non-scaling-stroke"
        />
      </svg>
      <p
        aria-hidden="true"
        className="flex justify-between gap-4 text-caption tabular"
      >
        <span>
          {formatTaux(String(premier.valeur))}, le{" "}
          {formatDate(new Date(premier.instant))}
        </span>
        <span>{points.length} derniers taux</span>
      </p>
    </div>
  );
}

function TauxDuJour({
  courant,
  historique,
}: {
  courant: TauxEnVigueur;
  historique: readonly TauxChange[];
}) {
  const id = React.useId();
  return (
    <section
      aria-labelledby={id}
      className="grid min-w-0 items-end gap-x-10 gap-y-6 rounded-xl bg-lilas p-6 text-encre-lilas md:p-8 lg:grid-cols-2"
    >
      <div className="flex min-w-0 flex-col gap-4">
        <h2 id={id} className="text-small font-semibold">
          Francs pour 1 dollar
        </h2>
        {courant.rate ? (
          <>
            <GrandChiffre className="text-taux leading-none tracking-tighter">
              {formatTaux(courant.rate)}
            </GrandChiffre>
            <p className="flex flex-wrap gap-x-1.5 text-small">
              <span className="font-semibold">
                En vigueur : 1 USD = {formatTaux(courant.rate)} CDF
              </span>
              <span>depuis le {formatDate(courant.effective_at)}</span>
            </p>
          </>
        ) : (
          <>
            <span
              aria-hidden="true"
              className="hachure block h-16 w-44 rounded-lg opacity-45"
            />
            <p className="text-small font-semibold">Aucun taux en vigueur</p>
          </>
        )}
      </div>
      <CourbeTaux taux={historique} />
    </section>
  );
}

/** Le mode de l'application (FR-TNT-006, Q19 du cahier des charges), dit à l'école. */
function RegleDuTaux() {
  return (
    <SectionPage titre="Comment le taux s'applique">
      <ListeDefinitions
        elements={[
          {
            libelle: "D'où il vient",
            valeur:
              "Votre école le saisit, puis le valide. L'application n'en reprend aucun d'elle-même.",
          },
          {
            libelle: "Qui s'en charge",
            valeur:
              "Le comptable, ou toute personne dont le rôle permet de « saisir et valider le taux de change ».",
          },
          {
            libelle: "Quand il change",
            valeur:
              "À la date d'effet du taux validé suivant. Un paiement déjà enregistré garde le sien.",
          },
          {
            libelle: "Arrondi",
            valeur:
              "Une seule fois, au plus proche : au centime en dollars, au franc en francs.",
          },
        ]}
      />
    </SectionPage>
  );
}

export function EcranTaux() {
  const { peut } = usePermissions();
  const gerer = peut("exchange_rate.manage");
  const [saisie, setSaisie] = React.useState<TauxChange | "nouveau" | null>(
    null,
  );
  const [aValider, setAValider] = React.useState<TauxChange | null>(null);
  const courant = useLecture<TauxEnVigueur>(`${CHEMIN}/current`);
  const liste = useListe<TauxChange>(CHEMIN);
  const valider = useEcriture<TauxChange, TauxChange>({
    chemin: (taux) => `${CHEMIN}/${taux.id}/validate`,
    corps: () => ({}),
    invalide: ["/finance/exchange-rates", "/finance/balances"],
    succes: (taux) =>
      taux.is_current
        ? "Taux validé : il est en vigueur."
        : "Taux validé.",
    apresSucces: () => setAValider(null),
  });
  const actuel = courant.data?.rate;
  const saisir = (variante: "primary" | "secondary") =>
    gerer ? (
      <Button variant={variante} onClick={() => setSaisie("nouveau")}>
        <Plus aria-hidden="true" className="size-4.5" />
        Saisir un taux
      </Button>
    ) : null;

  return (
    <CorpsPage>
      <EntetePage
        titre="Taux de change"
        precision="dollar et franc"
        actions={saisir("primary")}
      />
      {courant.data ? (
        <TauxDuJour
          courant={courant.data}
          historique={liste.page === 1 ? (liste.lecture.data?.items ?? []) : []}
        />
      ) : null}
      <TableauListe
        liste={liste}
        legende="Historique des taux de change"
        entite={{ singulier: "taux", pluriel: "taux" }}
        cle={(taux) => taux.id}
        colonnes={[
          {
            cle: "effective_at",
            titre: "Date d'effet",
            rendu: (taux) => formatDateHeure(taux.effective_at),
          },
          {
            cle: "rate",
            titre: "Taux",
            alignement: "droite",
            mobile: "valeur",
            rendu: phraseTaux,
          },
          { cle: "source", titre: "Source", rendu: (taux) => taux.source },
          {
            cle: "entered_by",
            titre: "Saisi par",
            secondaire: true,
            mobile: "masquee",
            rendu: (taux) => taux.entered_by?.label ?? "—",
          },
          {
            cle: "validated_by",
            titre: "Validé par",
            secondaire: true,
            mobile: "masquee",
            rendu: (taux) => taux.validated_by?.label ?? "—",
          },
          {
            cle: "status",
            titre: "État",
            rendu: (taux) =>
              taux.status === "draft" ? (
                <Statut ton="warning" icone={Clock3}>
                  À valider
                </Statut>
              ) : (
                <Statut>{taux.is_current ? "En vigueur" : "Validé"}</Statut>
              ),
          },
        ]}
        actions={
          gerer
            ? (taux) =>
                taux.status === "draft" ? (
                  <span className="inline-flex gap-1">
                    <Button
                      variant="ghost"
                      size="sm"
                      aria-label={`Corriger le taux du ${formatDateHeure(taux.effective_at)}`}
                      onClick={() => setSaisie(taux)}
                    >
                      Corriger
                    </Button>
                    <Button
                      variant="secondary"
                      size="sm"
                      aria-label={`Valider le taux du ${formatDateHeure(taux.effective_at)}`}
                      onClick={() => {
                        valider.reset();
                        setAValider(taux);
                      }}
                    >
                      Valider
                    </Button>
                  </span>
                ) : null
            : undefined
        }
        vide={
          <EmptyState
            title="Aucun taux n'est saisi."
            description="Un taux validé est nécessaire pour encaisser en francs une facture en dollars, et inversement."
            action={saisir("secondary")}
          />
        }
      />

      <RegleDuTaux />

      <Sheet
        open={saisie !== null}
        onOpenChange={(ouvert) => !ouvert && setSaisie(null)}
      >
        <SheetContent
          titre={saisie === "nouveau" ? "Saisir un taux" : "Corriger le taux"}
          description="Le taux s'applique après validation, à partir de sa date d'effet."
        >
          {saisie ? (
            <FormulaireTaux
              taux={saisie === "nouveau" ? null : saisie}
              actuel={actuel}
              surFin={() => setSaisie(null)}
            />
          ) : null}
        </SheetContent>
      </Sheet>

      <ConfirmDialog
        open={aValider !== null}
        onOpenChange={(ouvert) => !ouvert && setAValider(null)}
        title="Valider ce taux ?"
        description={
          aValider ? (
            <>
              <p className="text-headline font-semibold text-texte-1 tabular">
                {phraseTaux(aValider)}
              </p>
              <p>
                Effet le {formatDateHeure(aValider.effective_at)}. Une fois
                validé, ce taux ne peut plus être modifié. Les opérations déjà
                enregistrées gardent leur propre taux.
              </p>
              <EcartTaux taux={Number(aValider.rate)} actuel={actuel} />
            </>
          ) : null
        }
        confirmLabel="Valider le taux"
        loading={valider.isPending}
        loadingLabel="Validation…"
        error={valider.error?.message}
        onConfirm={() => aValider && valider.mutate(aValider)}
      />
    </CorpsPage>
  );
}
