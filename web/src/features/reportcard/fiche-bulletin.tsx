"use client";

/**
 * Un bulletin (US-12-04, US-12-06, US-12-07) : aperçu fidèle, document PDF,
 * conduite et application, relecture en série, publication, avenant, versions.
 */

import * as React from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import {
  ChevronLeft,
  ChevronRight,
  CircleCheck,
  Clock,
  Download,
  FileClock,
  FilePen,
  ListChecks,
  type LucideIcon,
} from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  texteOptionnel,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { ApercuDocument } from "@/components/patterns/apercu-document";
import { useAvertissementSortie } from "@/components/patterns/barre-actions";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { GrandChiffre } from "@/components/patterns/grand-chiffre";
import { Initiales } from "@/components/patterns/initiales";
import { LigneListe, ListeGroupee } from "@/components/patterns/liste-groupee";
import { MenuActions } from "@/components/patterns/menu-actions";
import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { StatusBadge, type StatusTone } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { PhotoEleve, usePhotosDeClasse } from "@/features/eleves/photo-eleve";
import { telecharger, type EchecApi } from "@/lib/api/client";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { useAnnee } from "@/lib/session";
import { FeuilleBulletin } from "./feuille";
import { ActeDePublication } from "./publication";
import {
  LIBELLES_STATUT,
  REGLES_ANNUELLES,
  court,
  incomplet,
  intitule,
  manques,
  ordinal,
  pourcentage,
  uneDecimale,
} from "./format";
import type {
  Bulletin,
  DetailBulletin,
  Echelon,
  Instantane,
  Modele,
  StatutBulletin,
} from "./types";

const TONS: Record<StatutBulletin, [StatusTone, LucideIcon]> = {
  draft: ["warning", Clock],
  generated: ["warning", Clock],
  reviewed: ["info", ListChecks],
  published: ["success", CircleCheck],
  amended: ["neutral", FileClock],
};

const lien = (id: string) => `/enseignement/bulletins/${id}`;

function lienDeClasse(bulletin: Bulletin): string {
  const recherche = new URLSearchParams({
    class_id: bulletin.class.id,
    period_id: bulletin.period?.id ?? "annuel",
  });
  return `/enseignement/bulletins?${recherche}`;
}

const schemaAppreciation = z.object({
  conduct: texteOptionnel(60),
  application: texteOptionnel(60),
});

function ChampAppreciation({
  nom,
  libelle,
  echelle,
}: {
  nom: string;
  libelle: string;
  echelle: readonly Echelon[];
}) {
  if (echelle.length === 0) {
    return <ChampTexte nom={nom} libelle={libelle} facultatif maxLength={60} />;
  }
  return (
    <ChampChoix
      nom={nom}
      libelle={libelle}
      facultatif
      optionVide="Non attribuée"
      options={echelle.map(({ code, label }) => ({
        valeur: code,
        libelle: `${code} · ${label}`,
      }))}
    />
  );
}

function FormulaireAppreciation({
  id,
  bulletin,
  modele,
  rappel,
  surModification,
  surFin,
}: {
  id: string;
  bulletin: DetailBulletin;
  modele: Modele;
  /** Une étape suivante attend que cette saisie soit réglée. */
  rappel: boolean;
  surModification: (modifiee: boolean) => void;
  /** Après chaque envoi, réussi ou refusé. */
  surFin: (enregistree: boolean) => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaAppreciation,
    valeurs: {
      conduct: bulletin.conduct ?? "",
      application: bulletin.application ?? "",
    },
  });
  const enregistrer = useEcriture<
    z.output<typeof schemaAppreciation>,
    DetailBulletin
  >({
    methode: "PUT",
    chemin: `/report-cards/${bulletin.id}/appraisal`,
    corps: (saisie) => ({ ...saisie, version: bulletin.version }),
    invalide: ["/report-cards"],
    succes: "Conduite et application enregistrées.",
  });
  const { isDirty: modifiee } = formulaire.formState;
  useAvertissementSortie(modifiee);
  React.useEffect(() => {
    surModification(modifiee);
    return () => surModification(false);
  }, [modifiee, surModification]);
  return (
    <Formulaire
      id={id}
      formulaire={formulaire}
      surEnvoi={async (saisie) => {
        try {
          await enregistrer.mutateAsync(saisie);
        } catch (erreur) {
          surFin(false);
          throw erreur;
        }
        surFin(true);
      }}
    >
      <div className="grid gap-4 md:max-xl:grid-cols-2">
        <ChampAppreciation
          nom="conduct"
          libelle="Conduite"
          echelle={modele.settings.conduct_scale}
        />
        <ChampAppreciation
          nom="application"
          libelle="Application"
          echelle={modele.settings.application_scale}
        />
      </div>
      {rappel && modifiee ? (
        <p role="alert" className="text-small text-alerte">
          Cette saisie n&apos;est pas encore sur le bulletin. Enregistrez-la,
          puis publiez.
        </p>
      ) : null}
      {/* L'action pleine de l'écran reste l'étape suivante, dans l'en-tête. */}
      <Button
        type="submit"
        variant="secondary"
        className="self-start"
        loading={formulaire.formState.isSubmitting}
      >
        Enregistrer
      </Button>
    </Formulaire>
  );
}

const schemaAvenant = z.object({
  reason: z
    .string()
    .trim()
    .min(5, "Expliquez la correction en quelques mots.")
    .max(500, "500 caractères au maximum."),
});

function FormulaireAvenant({
  bulletin,
  surFin,
}: {
  bulletin: DetailBulletin;
  surFin: () => void;
}) {
  const router = useRouter();
  const formulaire = useFormulaire({
    schema: schemaAvenant,
    valeurs: { reason: "" },
  });
  const corriger = useEcriture<z.output<typeof schemaAvenant>, DetailBulletin>({
    chemin: `/report-cards/${bulletin.id}/amend`,
    invalide: ["/report-cards"],
    succes: "Nouvelle version créée. Relisez-la, puis publiez-la.",
    apresSucces: (nouveau) => {
      surFin();
      router.push(lien(nouveau.id));
    },
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={corriger.mutateAsync}>
      <p className="text-small text-texte-2">
        La nouvelle version reprend les résultats actuels. Corrigez donc
        d&apos;abord les notes et recalculez les résultats. Les familles gardent
        la version actuelle jusqu&apos;à la publication de la nouvelle.
      </p>
      <ChampZoneTexte
        nom="reason"
        libelle="Motif de la correction"
        aide="Il est imprimé sur le bulletin et conservé dans l'historique."
        maxLength={500}
      />
      <ActionsFormulaire libelle="Créer l'avenant" surAnnulation={surFin} />
    </Formulaire>
  );
}

/** Comment le résultat est obtenu, d'après le contenu figé du bulletin. */
function DetailCalcul({ bulletin }: { bulletin: Instantane }) {
  const { decision, result: resultat } = bulletin;
  const conditions = decision?.rule.conditions;
  return (
    <details className="group text-small print:hidden">
      <summary className="flex min-h-11 w-fit cursor-pointer items-center font-semibold text-action">
        Voir le calcul
      </summary>
      <dl className="flex max-w-texte flex-col gap-3 pt-1 pb-2">
        <div>
          <dt className="text-texte-2">Formule</dt>
          <dd>{bulletin.rules.formula}</dd>
          <dd className="tabular">
            {bulletin.annual?.rule === "average_semester_percentages"
              ? `(${bulletin.annual.semesters
                  .filter((semestre) => semestre.percentage !== null)
                  .map((semestre) => uneDecimale(semestre.percentage))
                  .join(" + ")}) ÷ ${
                  bulletin.annual.semesters.filter((s) => s.percentage !== null)
                    .length
                } = ${pourcentage(resultat.percentage)}`
              : `${uneDecimale(resultat.points)} ÷ ${uneDecimale(resultat.max)} × 100 = ${pourcentage(resultat.percentage)}`}
          </dd>
        </div>
        {bulletin.annual ? (
          <div>
            <dt className="text-texte-2">Règle annuelle</dt>
            <dd>{REGLES_ANNUELLES[bulletin.annual.rule].libelle}</dd>
          </div>
        ) : null}
        <div>
          <dt className="text-texte-2">Arrondi et classement</dt>
          <dd>
            Aucun arrondi pendant le calcul, une décimale à l&apos;affichage. À
            pourcentage égal, l&apos;ordre alphabétique décide.
          </dd>
        </div>
        {decision ? (
          <div>
            <dt className="text-texte-2">Décision : {decision.label}</dt>
            <dd>
              Règle « {decision.rule.name} » : réussite à partir de{" "}
              {court(decision.rule.pass_percentage)} %
              {conditions?.max_failed_subjects !== undefined &&
              conditions.min_subject_percentage !== undefined
                ? `, avec ${conditions.max_failed_subjects} cours au plus sous ${court(conditions.min_subject_percentage)} % (${decision.failed_subjects} ici)`
                : ""}
              .
            </dd>
          </div>
        ) : null}
      </dl>
    </details>
  );
}

/** Celle de la fiche de l'élève, comme au PDF ; rien s'il n'en a pas. */
function PhotoDuBulletin({ bulletin }: { bulletin: DetailBulletin }) {
  const { id, display_name: nom } = bulletin.student;
  const version = usePhotosDeClasse(bulletin.class.id).get(id);
  return version ? (
    <PhotoEleve id={id} nom={nom} version={version} className="size-20 rounded-md" />
  ) : null;
}

/** Où se situe la classe : l'élève se lit à côté, dans le grand chiffre. */
function ResultatsDeLaClasse({ bulletin }: { bulletin: Instantane }) {
  const { statistics: statistiques } = bulletin;
  if (!statistiques) return null;
  const reperes = [
    ["Moyenne", statistiques.average],
    ["Le plus haut", statistiques.maximum],
    ["Le plus bas", statistiques.minimum],
  ] as const;
  return (
    <SectionPage titre="Résultats de la classe">
      <dl className="flex flex-col text-small">
        {reperes.map(([libelle, valeur]) => (
          <div
            key={libelle}
            className="flex justify-between gap-4 border-b border-separateur py-2 last:border-b-0"
          >
            <dt className="text-texte-2">{libelle}</dt>
            <dd className="font-semibold tabular">{pourcentage(valeur)}</dd>
          </div>
        ))}
      </dl>
    </SectionPage>
  );
}

/** L'appréciation de chaque cours, selon l'échelle de l'école ; une colonne par partie
    de l'année sur un bulletin annuel. */
function AppreciationsParCours({ bulletin }: { bulletin: Instantane }) {
  const appreciation = (rangBloc: number, rang: number) =>
    bulletin.blocks[rangBloc]?.subjects[rang]?.result?.appreciation ?? null;
  const cours = bulletin.blocks[0]?.subjects ?? [];
  const aucune = !cours.some((_, rang) =>
    bulletin.blocks.some((_, bloc) => appreciation(bloc, rang)),
  );
  if (aucune) return null;
  return (
    <SectionPage titre="Appréciation par cours">
      <dl className="flex flex-col text-small">
        {cours.map((ligne, rang) => (
          <div
            key={ligne.class_subject_id}
            className="flex justify-between gap-4 border-b border-separateur py-2 last:border-b-0"
          >
            <dt className="min-w-0 break-words text-texte-2">{ligne.name}</dt>
            <dd className="text-right font-semibold">
              {bulletin.blocks.length > 1
                ? bulletin.blocks.map((bloc, rangBloc) => (
                    <span key={bloc.period.id} className="block">
                      {bloc.period.name} :{" "}
                      {appreciation(rangBloc, rang) ?? "—"}
                    </span>
                  ))
                : (appreciation(0, rang) ?? "—")}
            </dd>
          </div>
        ))}
      </dl>
    </SectionPage>
  );
}

/** Ce que la famille lira d'abord : le résultat, la place, la décision. */
function Resultat({ bulletin }: { bulletin: DetailBulletin }) {
  const { result: resultat, decision, rules } = bulletin.snapshot;
  return (
    <section
      aria-label="Résultat"
      className="flex flex-col gap-1 rounded-xl bg-lilas p-5 text-encre-lilas"
    >
      <h2 className="text-small font-semibold">
        {bulletin.type === "annual" ? "Résultat annuel" : "Résultat"}
      </h2>
      <GrandChiffre>{pourcentage(resultat.percentage)}</GrandChiffre>
      <p className="text-small">
        {[
          rules.show_rank && resultat.rank !== null
            ? `${ordinal(resultat.rank, bulletin.snapshot.student.gender)} sur ${resultat.ranked_count}`
            : null,
          decision?.label,
        ]
          .filter(Boolean)
          .join(" · ")}
      </p>
    </section>
  );
}

function BandeauEtat({ bulletin }: { bulletin: DetailBulletin }) {
  if (!bulletin.checksum_valid) {
    return (
      <Alerte ton="danger" titre="Ce bulletin ne correspond plus à son empreinte.">
        Son contenu a été modifié en dehors de l&apos;application. Ne
        l&apos;imprimez pas et prévenez l&apos;administrateur de la plateforme.
      </Alerte>
    );
  }
  if (bulletin.status === "amended") {
    const actuelle = bulletin.published_id;
    return (
      <Alerte
        ton="attention"
        titre="Cette version a été remplacée par un avenant."
        action={
          actuelle ? (
            <Button asChild variant="secondary">
              <Link href={lien(actuelle)}>Voir la version publiée</Link>
            </Button>
          ) : undefined
        }
      />
    );
  }
  if (bulletin.status === "published") return null;
  return (
    <>
      {bulletin.revision > 1 && bulletin.published_id ? (
        <Alerte
          titre="Avenant en préparation."
          action={
            <Button asChild variant="secondary">
              <Link href={lien(bulletin.published_id)}>
                Voir la version publiée
              </Link>
            </Button>
          }
        >
          Motif : {bulletin.amendment_reason}. Les familles lisent encore la
          version précédente.
        </Alerte>
      ) : null}
      {incomplet(bulletin) ? (
        <Alerte
          ton="attention"
          titre={`Bulletin incomplet : ${manques(bulletin)}.`}
        >
          Les notes manquantes ne comptent pas dans les totaux.
        </Alerte>
      ) : null}
    </>
  );
}

function Contenu({ bulletin }: { bulletin: DetailBulletin }) {
  const router = useRouter();
  const [enRoute, naviguer] = React.useTransition();
  const { lectureSeule } = useAnnee();
  const [publication, setPublication] = React.useState(false);
  const [avenant, setAvenant] = React.useState(false);
  const [echecPdf, setEchecPdf] = React.useState<EchecApi | null>(null);
  // Conduite et application saisies mais pas encore enregistrées.
  const idAppreciation = React.useId();
  const [enSuspens, setEnSuspens] = React.useState(false);
  const [rappel, setRappel] = React.useState(false);
  const relireEnsuite = React.useRef(false);
  const { actions } = bulletin;
  const voitClasse = actions.appraise || actions.review || actions.publish || actions.amend;

  // Relecture en série : les bulletins de la classe, dans l'ordre de la liste.
  const classe = useLecture<{ items: Bulletin[] }>(
    voitClasse ? "/report-cards" : null,
    {
      parametres: {
        class_id: bulletin.class.id,
        period_id: bulletin.period?.id,
        type: bulletin.type,
      },
    },
  );
  const freres = classe.data?.items ?? [];
  const rang = freres.findIndex((b) => b.id === bulletin.id);
  const precedent = rang > 0 ? freres[rang - 1] : undefined;
  const suivant = rang >= 0 ? freres[rang + 1] : undefined;
  const aRelireEnsuite = [
    ...freres.slice(rang + 1),
    ...freres.slice(0, Math.max(rang, 0)),
  ].find((b) => b.status === "generated" || b.status === "draft");

  // ← et → passent d'un bulletin à l'autre, sauf si un élément a le focus :
  // onglets, champs et tableau ont leurs propres flèches.
  const hrefPrecedent = precedent && lien(precedent.id);
  const hrefSuivant = suivant && lien(suivant.id);
  React.useEffect(() => {
    const surTouche = (evenement: KeyboardEvent) => {
      if (evenement.ctrlKey || evenement.metaKey || evenement.altKey) return;
      if (document.activeElement !== document.body) return;
      const cible =
        evenement.key === "ArrowLeft"
          ? hrefPrecedent
          : evenement.key === "ArrowRight"
            ? hrefSuivant
            : undefined;
      if (cible) router.push(cible);
    };
    window.addEventListener("keydown", surTouche);
    return () => window.removeEventListener("keydown", surTouche);
  }, [hrefPrecedent, hrefSuivant, router]);

  const modele = useLecture<Modele>(
    actions.appraise ? "/report-cards/template" : null,
  );
  const relire = useEcriture<{ ids: string[] }>({
    chemin: "/report-cards/review",
    invalide: ["/report-cards"],
    succes: "Bulletin relu.",
    apresSucces: () => {
      if (aRelireEnsuite) {
        naviguer(() => router.push(lien(aRelireEnsuite.id)));
      }
    },
  });
  const publier = useEcriture<{ ids: string[]; accept_incomplete: boolean }>({
    chemin: "/report-cards/publish",
    invalide: ["/report-cards"],
    succes: "Bulletin publié. La famille est prévenue.",
    apresSucces: () => setPublication(false),
  });
  const nomFichier = `bulletin-${bulletin.number}.pdf`;
  const cheminPdf = `/report-cards/${bulletin.id}/pdf`;

  const formulaireAppreciation = () =>
    document.getElementById(idAppreciation) as HTMLFormElement | null;

  let etape: React.ReactNode = null;
  // En route vers le suivant, « Publier » ne prend pas la place du bouton.
  if (!lectureSeule && (actions.review || enRoute)) {
    etape = (
      <Button
        loading={relire.isPending || enRoute}
        loadingText="Enregistrement…"
        onClick={() => {
          if (!enSuspens) {
            relire.mutate({ ids: [bulletin.id] });
            return;
          }
          // Passer au suivant ne doit pas perdre la saisie : elle part d'abord.
          relireEnsuite.current = true;
          formulaireAppreciation()?.requestSubmit();
        }}
      >
        {aRelireEnsuite ? "Relu, passer au suivant" : "Marquer comme relu"}
      </Button>
    );
  } else if (!lectureSeule && actions.publish) {
    etape = (
      <Button
        onClick={() => {
          setRappel(enSuspens);
          if (!enSuspens) setPublication(true);
          else {
            formulaireAppreciation()
              ?.querySelector<HTMLButtonElement>("button[type=submit]")
              ?.focus();
          }
        }}
      >
        Publier
      </Button>
    );
  }

  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        className="print:hidden"
        avant={
          <Initiales
            nom={bulletin.student.display_name}
            taille="lg"
            className="max-md:hidden"
          />
        }
        titre={bulletin.student.display_name}
        precision={intitule(bulletin)}
        parent={{ href: lienDeClasse(bulletin), libelle: "Bulletins" }}
        contexte={[
          bulletin.class.display_name,
          bulletin.number,
          <StatusBadge
            key="statut"
            tone={TONS[bulletin.status][0]}
            icon={TONS[bulletin.status][1]}
          >
            {LIBELLES_STATUT[bulletin.status]}
          </StatusBadge>,
        ]}
        actions={
          <>
            {etape}
            <Button
              variant="secondary"
              onClick={async () => {
                setEchecPdf(null);
                const resultat = await telecharger(cheminPdf, nomFichier);
                if (!resultat.ok) setEchecPdf(resultat);
              }}
            >
              <Download aria-hidden="true" className="size-4.5" />
              PDF
            </Button>
            <MenuActions
              contour
              libelle="Autres opérations sur le bulletin"
              actions={[
                !lectureSeule &&
                  actions.amend && {
                    libelle: "Corriger par un avenant",
                    icone: FilePen,
                    surChoix: () => setAvenant(true),
                  },
              ]}
            />
          </>
        }
      />

      {freres.length > 1 && rang >= 0 ? (
        <nav
          aria-label="Bulletins de la classe"
          className="flex items-center justify-between gap-3 rounded-full bg-structure p-1 text-small print:hidden"
        >
          {precedent ? (
            <Button asChild variant="ghost" size="sm" className="min-w-0 shrink">
              <Link href={lien(precedent.id)}>
                <ChevronLeft aria-hidden="true" className="size-4" />
                <span className="truncate">{precedent.student.display_name}</span>
              </Link>
            </Button>
          ) : (
            <span className="w-4" />
          )}
          <span className="shrink-0 font-medium text-texte-2 tabular">
            {rang + 1} sur {freres.length}
          </span>
          {suivant ? (
            <Button asChild variant="ghost" size="sm" className="min-w-0 shrink">
              <Link href={lien(suivant.id)}>
                <span className="truncate">{suivant.student.display_name}</span>
                <ChevronRight aria-hidden="true" className="size-4" />
              </Link>
            </Button>
          ) : (
            <span className="w-4" />
          )}
        </nav>
      ) : null}

      {relire.error ? (
        <AlerteErreur
          titre={relire.error.message}
          requestId={relire.error.requestId}
        />
      ) : null}
      {echecPdf ? (
        <AlerteErreur titre={echecPdf.message} requestId={echecPdf.requestId} />
      ) : null}
      <BandeauEtat bulletin={bulletin} />

      {/* Le document à gauche, ce que l'on y porte à droite ; l'un sous l'autre
          sur un écran étroit. */}
      <div className="grid items-start gap-8 xl:grid-cols-[minmax(0,1fr)_17.5rem]">
        <aside className="flex min-w-0 flex-col gap-7 xl:order-2 print:hidden">
          <Resultat bulletin={bulletin} />
          <ResultatsDeLaClasse bulletin={bulletin.snapshot} />
          {actions.appraise && !lectureSeule && modele.data ? (
            <SectionPage
              titre="Conduite et application"
              aide={
                bulletin.status === "reviewed"
                  ? "Les modifier demandera une nouvelle relecture."
                  : undefined
              }
            >
              <FormulaireAppreciation
                key={`${bulletin.id}-${bulletin.version}`}
                id={idAppreciation}
                bulletin={bulletin}
                modele={modele.data}
                rappel={rappel}
                surModification={setEnSuspens}
                surFin={(enregistree) => {
                  if (enregistree && relireEnsuite.current) {
                    relire.mutate({ ids: [bulletin.id] });
                  }
                  relireEnsuite.current = false;
                }}
              />
            </SectionPage>
          ) : null}
          <AppreciationsParCours bulletin={bulletin.snapshot} />
          {bulletin.snapshot.verification_code ? (
            <p className="text-small text-texte-2">
              Le code QR imprimé mène à{" "}
              <Link
                href={`/verifier/${bulletin.snapshot.verification_code.replaceAll("-", "")}`}
                target="_blank"
                rel="noreferrer"
                className="font-medium text-action underline underline-offset-3"
              >
                la page de vérification
              </Link>
              , sans le nom de l&apos;élève.
            </p>
          ) : null}
        </aside>
        <div className="min-w-0">
          <Onglets
            libelle="Contenu du bulletin"
            className="print:[&_[role=tablist]]:hidden"
            onglets={[
              {
                cle: "bulletin",
                libelle: "Bulletin",
                contenu: (
                  <div className="flex flex-col gap-4">
                    <div className="rounded-xl bg-structure p-2 md:p-4 print:p-0">
                      <FeuilleBulletin
                        bulletin={bulletin.snapshot}
                        statut={bulletin.status}
                        photo={
                          bulletin.snapshot.student_photo ? (
                            <PhotoDuBulletin bulletin={bulletin} />
                          ) : null
                        }
                      />
                    </div>
                    <DetailCalcul bulletin={bulletin.snapshot} />
                  </div>
                ),
              },
              {
                cle: "document",
                libelle: "Document PDF",
                contenu: (
                  <ApercuDocument
                    key={bulletin.version}
                    chemin={cheminPdf}
                    titre={`Bulletin de ${bulletin.student.display_name}`}
                    nomFichier={nomFichier}
                  />
                ),
              },
              ...(bulletin.versions.length > 1
                ? [
                    {
                      cle: "versions",
                      libelle: "Versions",
                      nombre: bulletin.versions.length,
                      contenu: (
                        <ListeGroupee titre="Versions du bulletin" titreMasque>
                          {bulletin.versions.map((version) => (
                            <LigneListe
                              key={version.id}
                              titre={version.number}
                              detail={
                                version.amendment_reason
                                  ? `Motif : ${version.amendment_reason}`
                                  : "Version d'origine"
                              }
                              valeur={
                                version.published_at
                                  ? `${LIBELLES_STATUT[version.status]}, publié le ${formatDate(version.published_at)}`
                                  : LIBELLES_STATUT[version.status]
                              }
                              href={
                                version.id === bulletin.id
                                  ? undefined
                                  : lien(version.id)
                              }
                            />
                          ))}
                        </ListeGroupee>
                      ),
                    },
                  ]
                : []),
            ]}
          />
        </div>
      </div>

      <ConfirmDialog
        open={publication}
        onOpenChange={(ouvert) => {
          setPublication(ouvert);
          if (!ouvert) publier.reset();
        }}
        title="Publier ce bulletin ?"
        description={
          <ActeDePublication
            nombre={1}
            objet={bulletin.student.display_name}
            detail={`${intitule(bulletin)}, ${bulletin.class.display_name}`}
          >
            {incomplet(bulletin) ? (
              <p className="rounded-lg bg-alerte-fond px-4 py-3 text-alerte">
                Attention : {manques(bulletin)}. Le bulletin sera publié en
                l&apos;état.
              </p>
            ) : null}
            {bulletin.revision > 1 ? (
              <p>La version précédente sera marquée « remplacée ».</p>
            ) : null}
          </ActeDePublication>
        }
        confirmLabel="Publier"
        loading={publier.isPending}
        loadingLabel="Publication…"
        error={publier.error?.message}
        onConfirm={() =>
          publier.mutate({
            ids: [bulletin.id],
            accept_incomplete: incomplet(bulletin),
          })
        }
      />
      <Sheet open={avenant} onOpenChange={setAvenant}>
        <SheetContent titre="Corriger par un avenant">
          <FormulaireAvenant
            bulletin={bulletin}
            surFin={() => setAvenant(false)}
          />
        </SheetContent>
      </Sheet>
    </CorpsPage>
  );
}

export function FicheBulletin({ id }: { id: string }) {
  const lecture = useLecture<DetailBulletin>(`/report-cards/${id}`);
  if (lecture.data) return <Contenu bulletin={lecture.data} />;
  return (
    <CorpsPage largeur="fiche">
      <EntetePage titre="Bulletin" />
      <EtatLecture
        lecture={lecture}
        titreErreur={
          lecture.error?.statut === 404
            ? "Ce bulletin n'existe pas ou n'est pas publié."
            : "Le bulletin n'a pas pu être chargé."
        }
      >
        {() => null}
      </EtatLecture>
    </CorpsPage>
  );
}
