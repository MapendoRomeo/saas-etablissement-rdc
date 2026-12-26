"use client";

/**
 * Relire un import d'élèves : ce qui est prêt, ce qu'il faut corriger, ce que
 * l'école connaît déjà. Confirmer enregistre les lignes prêtes ; les autres
 * attendent ici.
 */

import * as React from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import {
  CircleAlert,
  CircleCheck,
  CircleSlash,
  Copy,
  Download,
  Pencil,
  RotateCcw,
  Trash2,
  Undo2,
  UserPlus,
} from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampDate,
  Formulaire,
  dateRequise,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { ChiffresCles } from "@/components/patterns/chiffres-cles";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { MenuActions } from "@/components/patterns/menu-actions";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import type { Colonne } from "@/components/patterns/tableau";
import { AccesRefuse } from "@/components/shell/acces-refuse";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Fenetre } from "@/features/eleves/dialogues-inscription";
import {
  LECTURES_ELEVES,
  optionsClasses,
  useClasses,
  usePeutImporter,
} from "@/features/eleves/donnees";
import { useFichier } from "@/features/eleves/import-fichier";
import {
  CiterDoublon,
  FeuilleLigne,
  useCorrection,
} from "@/features/eleves/import-ligne";
import type {
  EtatLigne,
  Import,
  LigneImport,
  ResumeImport,
} from "@/features/eleves/import-types";
import { pluriel } from "@/features/eleves/libelles";
import {
  ErreurApi,
  useEcriture,
  useInvalider,
  useLecture,
} from "@/lib/api/requetes";
import { aujourdhui, formatDate } from "@/lib/format";

const RETOUR = { href: "/eleves/import", libelle: "Importer des élèves" };

const LIBELLES_ETAT: Record<EtatLigne, string> = {
  error: "À corriger",
  duplicate: "Peut-être déjà connus",
  ready: "Prêts",
  skipped: "Laissés de côté",
  imported: "Importés",
};

const FILTRES_ETAT = {
  ...LIBELLES_ETAT,
  noticed: "Prêts, avec une remarque",
} as const;

const eleves = (nombre: number) => pluriel(nombre, "élève", "élèves");

export function ApercuImport({ id }: { id: string }) {
  return usePeutImporter() ? <Apercu id={id} /> : <AccesRefuse />;
}

function Apercu({ id }: { id: string }) {
  const lecture = useLecture<ResumeImport>(`/students/imports/${id}`);
  return (
    <CorpsPage>
      {lecture.data ? null : (
        <EntetePage titre="Relire l'import" parent={RETOUR} />
      )}
      <EtatLecture
        lecture={lecture}
        titreErreur="Cet import n'a pas pu être chargé."
      >
        {(resume) =>
          resume.status === "cancelled" ? (
            <ImportAnnule resume={resume} />
          ) : (
            <Relecture resume={resume} />
          )
        }
      </EtatLecture>
    </CorpsPage>
  );
}

function contexte({ file_name, created_at, created_by, academic_year }: ResumeImport) {
  return [
    file_name,
    `déposé le ${formatDate(created_at)}${created_by.label ? ` par ${created_by.label}` : ""}`,
    academic_year.name,
  ];
}

function ImportAnnule({ resume }: { resume: ResumeImport }) {
  return (
    <>
      <EntetePage
        titre="Import annulé"
        contexte={contexte(resume)}
        parent={RETOUR}
      />
      <Alerte
        titre={`Annulé le ${formatDate(resume.cancelled_at ?? resume.created_at)}.`}
        action={
          <Button asChild variant="secondary">
            <Link href="/eleves/import">Importer un autre fichier</Link>
          </Button>
        }
      >
        {resume.imported_count > 1
          ? `Ses ${resume.imported_count} élèves ont été retirés.`
          : "Son élève a été retiré."}
      </Alerte>
    </>
  );
}

type Fenetres = "confirmer" | "annuler" | "abandonner";

function Relecture({ resume }: { resume: ResumeImport }) {
  const router = useRouter();
  const invalider = useInvalider();
  const { id, counts, status } = resume;
  const [fenetre, setFenetre] = React.useState<Fenetres | null>(null);
  const [corrigee, setCorrigee] = React.useState<LigneImport | null>(null);
  const annote = useFichier(`/students/imports/${id}/file`, "eleves-a-corriger");
  const liste = useListe<LigneImport>(`/students/imports/${id}/rows`, {
    filtres: ["state"],
  });
  const decider = useCorrection(id);
  const annuler = useEcriture<void, { students: number }>({
    chemin: `/students/imports/${id}/cancel`,
    invalide: LECTURES_ELEVES,
    succes: ({ students }) =>
      `${pluriel(students, "élève retiré", "élèves retirés")}.`,
    apresSucces: () => setFenetre(null),
  });
  const abandonner = useEcriture<void>({
    methode: "DELETE",
    chemin: `/students/imports/${id}`,
    // Un brouillon disparaît : relire sa page rendrait une erreur.
    invalide: status === "draft" ? [] : ["/students/imports"],
    succes:
      status === "draft" ? "Fichier abandonné." : "Lignes restantes abandonnées.",
    apresSucces: () => {
      setFenetre(null);
      if (status === "draft") router.push("/eleves/import");
    },
  });
  const restantes = counts.total - counts.imported;
  const aRegler = counts.error + counts.duplicate;
  const filtrer = (etat: keyof typeof FILTRES_ETAT) =>
    `/eleves/import/${id}?state=${etat}`;

  const actionsDe = (ligne: LigneImport) => {
    if (ligne.state === "imported") return null;
    const envoyer = (decision: "create" | "skip" | "") =>
      decider.mutate({ line: ligne.line, version: ligne.version, decision });
    return (
      <MenuActions
        libelle={`Actions pour la ligne ${ligne.line}`}
        actions={
          ligne.state === "skipped"
            ? [
                {
                  libelle: "Reprendre cette ligne",
                  icone: RotateCcw,
                  surChoix: () => envoyer(""),
                },
              ]
            : [
                {
                  libelle: "Corriger",
                  icone: Pencil,
                  surChoix: () => setCorrigee(ligne),
                },
                ligne.state === "duplicate" && {
                  libelle: "Importer quand même",
                  icone: UserPlus,
                  surChoix: () => envoyer("create"),
                },
                {
                  libelle: "Laisser de côté",
                  icone: CircleSlash,
                  surChoix: () => envoyer("skip"),
                },
              ]
        }
      />
    );
  };

  const colonnes: readonly Colonne<LigneImport>[] = [
    {
      cle: "display_name",
      titre: "Élève",
      rendu: (ligne) => <NomDeLigne ligne={ligne} surOuverture={setCorrigee} />,
    },
    {
      cle: "line",
      titre: "Ligne",
      mobile: "precision",
      className: "tabular",
      rendu: ({ line }) => line,
    },
    {
      cle: "class",
      titre: "Classe",
      rendu: ({ values, student }) =>
        values.class ?? student?.class?.display_name ?? "",
    },
    {
      cle: "guardian",
      titre: "Tuteur",
      mobile: "precision",
      rendu: ({ values }) =>
        [
          [values.guardian1_last_name, values.guardian1_first_name]
            .filter(Boolean)
            .join(" "),
          values.guardian1_phone ?? values.guardian1_email,
        ]
          .filter(Boolean)
          .join(", "),
    },
    {
      cle: "state",
      titre: "À savoir",
      className: "min-w-64",
      rendu: (ligne) => <EtatDeLigne ligne={ligne} />,
    },
  ];

  return (
    <>
      <EntetePage
        titre="Relire l'import"
        precision={pluriel(counts.total, "ligne", "lignes")}
        contexte={contexte(resume)}
        parent={RETOUR}
        actions={
          <>
            {counts.ready > 0 ? (
              <Button onClick={() => setFenetre("confirmer")}>
                Importer {eleves(counts.ready)}
              </Button>
            ) : null}
            <MenuActions
              libelle="Autres actions"
              contour
              actions={[
                restantes > counts.skipped && {
                  libelle: "Télécharger les lignes annotées (Excel)",
                  icone: Download,
                  surChoix: () => void annote.charger("xlsx"),
                },
                restantes > counts.skipped && {
                  libelle: "Télécharger les lignes annotées (CSV)",
                  icone: Download,
                  surChoix: () => void annote.charger("csv"),
                },
                restantes > 0 && {
                  libelle:
                    status === "draft"
                      ? "Abandonner ce fichier"
                      : "Abandonner les lignes restantes",
                  icone: Trash2,
                  destructive: true,
                  surChoix: () => setFenetre("abandonner"),
                },
                status === "imported" && {
                  libelle: "Annuler l'import",
                  icone: Undo2,
                  destructive: true,
                  surChoix: () => setFenetre("annuler"),
                },
              ]}
            />
          </>
        }
      />
      {status === "imported" ? (
        <Alerte
          ton="succes"
          titre={`${pluriel(resume.imported_count, "élève est", "élèves sont")} dans l'école.`}
          action={
            <Button asChild variant="secondary">
              <Link href="/eleves">Voir les élèves</Link>
            </Button>
          }
        >
          {aRegler + counts.ready > 0
            ? "Les lignes qui restent attendent ici : corrigez-les, puis importez-les à leur tour."
            : "Vérifiez les tuteurs avant de leur ouvrir un accès."}
        </Alerte>
      ) : null}
      {annote.echec ? <AlerteErreur titre={annote.echec.message} /> : null}
      {decider.error ? <AlerteErreur titre={decider.error.message} /> : null}
      <ChiffresCles
        chiffres={[
          {
            libelle: "Prêts",
            valeur: counts.ready,
            contexte:
              resume.noticed > 0
                ? `dont ${resume.noticed} avec une remarque à relire`
                : "s'importent tels quels",
            href: filtrer("ready"),
          },
          {
            libelle: "À corriger",
            valeur: counts.error,
            contexte: "il manque une information, ou elle ne se lit pas",
            href: filtrer("error"),
          },
          {
            libelle: "Peut-être déjà connus",
            valeur: counts.duplicate,
            contexte: "ressemblent à un autre élève",
            href: filtrer("duplicate"),
          },
          ...(counts.imported > 0
            ? [
                {
                  libelle: "Importés",
                  valeur: counts.imported,
                  contexte: "sont dans l'école",
                  href: filtrer("imported"),
                },
              ]
            : []),
        ]}
      />
      <AvisSurLeFichier resume={resume} />
      {resume.without_class > 0 ? (
        <Alerte
          ton="attention"
          titre={`${pluriel(resume.without_class, "élève prêt n'a", "élèves prêts n'ont")} pas de classe.`}
          action={
            <Button asChild variant="secondary">
              <Link href={filtrer("noticed")}>Voir les remarques</Link>
            </Button>
          }
        >
          Sans classe, un élève est enregistré mais pas inscrit. Si votre fichier
          écrit la classe une seule fois pour plusieurs élèves, recopiez-la sur
          chaque ligne, puis déposez-le de nouveau.
        </Alerte>
      ) : null}
      {resume.unknown_classes.length > 0 ? (
        <ClassesInconnues resume={resume} />
      ) : null}
      <SectionPage titre="Lignes du fichier">
        <TableauListe
          liste={liste}
          legende="Lignes du fichier"
          entite={{ singulier: "ligne", pluriel: "lignes" }}
          filtres={[
            {
              cle: "state",
              libelle: "État",
              options: Object.entries(FILTRES_ETAT).map(([valeur, libelle]) => ({
                valeur,
                libelle,
              })),
            },
          ]}
          colonnes={colonnes}
          cle={({ line }) => String(line)}
          actions={actionsDe}
        />
      </SectionPage>

      {corrigee ? (
        <FeuilleLigne
          key={corrigee.line}
          resume={resume}
          ligne={corrigee}
          surFermeture={() => setCorrigee(null)}
        />
      ) : null}
      {fenetre === "confirmer" ? (
        <Confirmation
          resume={resume}
          aRegler={aRegler}
          surFermeture={() => setFenetre(null)}
        />
      ) : null}
      <ConfirmDialog
        open={fenetre === "annuler"}
        onOpenChange={(ouverte) => {
          if (!ouverte) setFenetre(null);
        }}
        title="Annuler cet import ?"
        description={
          <p>
            {resume.imported_count > 1
              ? `Les ${resume.imported_count} élèves importés sont retirés`
              : "L'élève importé est retiré"}
            , avec leurs inscriptions et les tuteurs créés pour eux. C&apos;est
            possible tant qu&apos;aucun n&apos;a de facture, de note, d&apos;appel
            ni de fiche modifiée.
            {restantes > 0
              ? ` ${restantes > 1 ? `Les ${restantes} lignes qui restent ici sont effacées` : "La ligne qui reste ici est effacée"} aussi.`
              : null}
          </p>
        }
        confirmLabel="Annuler l'import"
        cancelLabel="Garder les élèves"
        variant="destructive"
        loading={annuler.isPending}
        loadingLabel="Annulation…"
        error={annuler.error?.message}
        onConfirm={() =>
          // Une annulation coupée va au bout elle aussi : la page relit où elle en est.
          annuler.mutate(undefined, {
            onError: () => void invalider("/students/imports"),
          })
        }
      />
      <ConfirmDialog
        open={fenetre === "abandonner"}
        onOpenChange={(ouverte) => {
          if (!ouverte) setFenetre(null);
        }}
        title={
          status === "draft"
            ? "Abandonner ce fichier ?"
            : "Abandonner les lignes restantes ?"
        }
        description={
          <p>
            {pluriel(restantes, "ligne est effacée", "lignes sont effacées")}, avec
            vos corrections.{" "}
            {counts.imported > 0
              ? "Les élèves déjà importés restent dans l'école."
              : "Aucun élève n'a été créé."}
          </p>
        }
        confirmLabel="Abandonner"
        cancelLabel="Continuer"
        variant="destructive"
        loading={abandonner.isPending}
        loadingLabel="Effacement…"
        error={abandonner.error?.message}
        onConfirm={() => abandonner.mutate()}
      />
    </>
  );
}

function NomDeLigne({
  ligne,
  surOuverture,
}: {
  ligne: LigneImport;
  surOuverture: (ligne: LigneImport) => void;
}) {
  const nom = ligne.display_name || "Sans nom";
  const classes = "font-semibold text-action underline-offset-4 hover:underline";
  if (ligne.student) {
    return (
      <Link href={`/eleves/${ligne.student.id}`} className={classes}>
        {nom}
      </Link>
    );
  }
  if (ligne.state === "skipped") {
    return <span className="text-texte-2">{nom}</span>;
  }
  return (
    <button
      type="button"
      className={`${classes} min-h-11 text-left md:min-h-0`}
      onClick={() => surOuverture(ligne)}
    >
      {nom}
      <span className="sr-only">, corriger la ligne {ligne.line}</span>
    </button>
  );
}

function EtatDeLigne({ ligne }: { ligne: LigneImport }) {
  const { state, errors, notices, duplicates } = ligne;
  const avis = notices.map(({ message }) => (
    <li key={message} className="text-caption text-texte-2">
      {message}
    </li>
  ));
  if (state === "imported") {
    return (
      <Statut ton="success" icone={CircleCheck}>
        Importé
      </Statut>
    );
  }
  if (state === "skipped") return <Statut>Laissé de côté</Statut>;
  return (
    <div className="flex flex-col gap-1 whitespace-normal">
      {state === "ready" ? <Statut>Prêt</Statut> : null}
      {state === "error" ? (
        <Statut ton="danger" icone={CircleAlert}>
          À corriger
        </Statut>
      ) : null}
      {state === "duplicate" ? (
        <Statut ton="warning" icone={Copy}>
          Peut-être déjà connu
        </Statut>
      ) : null}
      <ul className="flex flex-col gap-0.5">
        {errors.map(({ field, column, message }) => (
          <li key={field}>
            <span className="font-medium">{column} : </span>
            {message}
          </li>
        ))}
        {state === "duplicate"
          ? duplicates.map((doublon) => (
              <li key={doublon.student?.id ?? doublon.line}>
                <CiterDoublon doublon={doublon} />
              </li>
            ))
          : null}
        {state === "ready" ? avis : null}
      </ul>
    </div>
  );
}

function AvisSurLeFichier({ resume }: { resume: ResumeImport }) {
  const { ignored_columns: ignorees, already_imported_at: deja } = resume;
  return (
    <>
      {deja && resume.status === "draft" ? (
        <Alerte
          ton="attention"
          titre={`Ce fichier a déjà été importé le ${formatDate(deja)}.`}
        >
          Les élèves qu&apos;il a créés sont signalés : vérifiez avant de les
          importer de nouveau.
        </Alerte>
      ) : null}
      {ignorees.length > 0 ? (
        <Alerte
          titre={`${ignorees.length > 1 ? "Colonnes laissées" : "Colonne laissée"} de côté : ${ignorees.join(", ")}.`}
        >
          Ce titre n&apos;est pas dans le modèle. Si l&apos;information compte,
          renommez la colonne, puis déposez le fichier de nouveau.
        </Alerte>
      ) : null}
    </>
  );
}

const SANS_CLASSE = "__sans__";

/** Un nom de classe inconnu se règle une fois pour toutes ses lignes. */
function ClassesInconnues({ resume }: { resume: ResumeImport }) {
  const { classes } = useClasses(resume.academic_year.id);
  const associer = useEcriture<
    { label: string; class_id: string | null },
    { count: number }
  >({
    methode: "PUT",
    chemin: `/students/imports/${resume.id}/classes`,
    invalide: ["/students/imports"],
    succes: ({ count }, { label }) =>
      `« ${label} » : ${pluriel(count, "ligne réglée", "lignes réglées")}.`,
  });
  return (
    <SectionPage
      titre="Classes à reconnaître"
      aide={`Ces noms ne sont pas ceux d'une classe ouverte en ${resume.academic_year.name}. Dites une fois à quelle classe chacun correspond.`}
    >
      {associer.error ? <AlerteErreur titre={associer.error.message} /> : null}
      <ul className="flex flex-col">
        {resume.unknown_classes.map(({ label, count }) => (
          <li
            key={label}
            className="flex flex-wrap items-center justify-between gap-x-6 gap-y-2 border-b border-separateur py-3 last:border-b-0"
          >
            <p>
              <span className="font-semibold">« {label} »</span>{" "}
              <span className="text-small text-texte-2">{eleves(count)}</span>
            </p>
            <Select
              // Aucune valeur : choisir règle la ligne, qui disparaît.
              value=""
              disabled={associer.isPending}
              onValueChange={(choix) =>
                associer.mutate({
                  label,
                  class_id: choix === SANS_CLASSE ? null : choix,
                })
              }
            >
              <SelectTrigger
                aria-label={`Classe de l'école pour « ${label} »`}
                className="w-full md:w-72"
              >
                <SelectValue placeholder="Choisir la classe" />
              </SelectTrigger>
              <SelectContent>
                {optionsClasses(classes).map(({ valeur, libelle }) => (
                  <SelectItem key={valeur} value={valeur}>
                    {libelle}
                  </SelectItem>
                ))}
                <SelectItem value={SANS_CLASSE}>
                  Sans classe pour l&apos;instant
                </SelectItem>
              </SelectContent>
            </Select>
          </li>
        ))}
      </ul>
    </SectionPage>
  );
}

/** Réponses qui ne disent pas si l'import a eu lieu : coupure, relais, délai dépassé. */
const ISSUES_INCONNUES: readonly number[] = [0, 503, 504];
const ENVOIS_MAX = 4;
const PAUSE_MS = 2_000;

const SCHEMA_CONFIRMATION = z.object({
  enrollment_date: dateRequise("Indiquez la date d'inscription.").refine(
    (date) => date <= aujourdhui(),
    "La date ne peut pas être dans le futur.",
  ),
});

function Confirmation({
  resume,
  aRegler,
  surFermeture,
}: {
  resume: ResumeImport;
  aRegler: number;
  surFermeture: () => void;
}) {
  const { counts, full_classes: pleines, capacity_blocked: bloquees } = resume;
  const invalider = useInvalider();
  const [longue, setLongue] = React.useState(false);
  const formulaire = useFormulaire({
    schema: SCHEMA_CONFIRMATION,
    valeurs: { enrollment_date: aujourdhui() },
  });
  const confirmer = useEcriture<Record<string, unknown>, Import>({
    chemin: `/students/imports/${resume.id}/confirm`,
    invalide: LECTURES_ELEVES,
    idempotente: true,
    succes: () =>
      `${pluriel(counts.ready, "élève importé", "élèves importés")}.`,
    apresSucces: surFermeture,
  });
  async function envoyer(saisie: z.output<typeof SCHEMA_CONFIRMATION>) {
    const demande = {
      ...saisie,
      version: resume.version,
      count: counts.ready,
      // Les classes trop pleines sont nommées juste au-dessus du bouton.
      confirm_capacity: pleines.length > 0,
    };
    for (let envoi = 1; ; envoi += 1) {
      try {
        await confirmer.mutateAsync(demande);
        return;
      } catch (erreur) {
        const statut = erreur instanceof ErreurApi ? erreur.statut : null;
        // Le serveur va au bout de l'import même sans la requête : la même demande, avec
        // la même clé, en attend le résultat et n'importe rien deux fois.
        if (
          statut !== null &&
          ISSUES_INCONNUES.includes(statut) &&
          envoi < ENVOIS_MAX
        ) {
          setLongue(true);
          await new Promise((suite) => setTimeout(suite, PAUSE_MS));
          continue;
        }
        setLongue(false);
        // L'école a changé entre-temps : la fenêtre reste, avec les nouveaux nombres.
        if (statut === 409) await invalider("/students/imports");
        throw erreur;
      }
    }
  }
  const sansClasse = resume.without_class;
  const phrases = [
    aRegler > 0 &&
      `${pluriel(aRegler, "autre ligne reste", "autres lignes restent")} ici, à régler quand vous voudrez.`,
    sansClasse > 0 &&
      `${pluriel(sansClasse, "élève n'a pas de classe : il sera enregistré", "élèves n'ont pas de classe : ils seront enregistrés")}, puis à inscrire.`,
    aRegler + sansClasse === 0 &&
      `Chaque élève entre dans sa classe, en ${resume.academic_year.name}.`,
  ];
  return (
    <Fenetre
      titre={`Importer ${eleves(counts.ready)} ?`}
      description={phrases.filter(Boolean).join(" ")}
      surFermeture={surFermeture}
    >
      <Formulaire formulaire={formulaire} surEnvoi={envoyer}>
        {pleines.length > 0 ? (
          <Alerte
            ton={bloquees ? "danger" : "attention"}
            titre={
              bloquees
                ? "Une classe n'a plus assez de places."
                : "Une classe dépassera ses places."
            }
          >
            <ul>
              {pleines.map(({ class: classe, capacity, student_count, requested }) => (
                <li key={classe.id}>
                  {classe.display_name} : {student_count + requested} élèves pour{" "}
                  {capacity} places
                </li>
              ))}
            </ul>
            {bloquees ? (
              <p>
                Augmentez ses places, ou laissez des élèves de côté avant
                d&apos;importer.
              </p>
            ) : null}
          </Alerte>
        ) : null}
        <ChampDate
          nom="enrollment_date"
          libelle="Inscrits depuis le"
          aide="Si l'année est déjà commencée, indiquez le premier jour de classe."
          max={aujourdhui()}
        />
        {longue ? (
          <p role="status" className="text-small text-texte-2">
            C&apos;est plus long que d&apos;habitude. L&apos;import continue, même si
            vous quittez cette page.
          </p>
        ) : null}
        <ActionsFormulaire
          libelle={`Importer ${eleves(counts.ready)}`}
          libelleEnCours="Import en cours…"
          desactive={bloquees && pleines.length > 0}
          surAnnulation={surFermeture}
        />
      </Formulaire>
    </Fenetre>
  );
}
