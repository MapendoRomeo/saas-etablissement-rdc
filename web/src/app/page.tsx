import type { ReactNode } from "react";

import { formatBuildVersion } from "@/lib/version";

/* Page d'accueil du socle web (S1) : démontre l'application des tokens du
 * design system (US-19-01, docs/ux/frontend-design-guidelines.md § B).
 * Tous les styles proviennent des tokens de globals.css : aucune couleur,
 * taille de police ou rayon n'est codé en dur. */

type Tone = "success" | "warning" | "danger" | "info" | "neutral";

const toneClasses: Record<Tone, string> = {
  success: "bg-success-bg text-success-600",
  warning: "bg-warning-bg text-warning-600",
  danger: "bg-danger-bg text-danger-600",
  info: "bg-info-bg text-info-600",
  neutral: "bg-neutral-100 text-neutral-700",
};

const iconProps = {
  viewBox: "0 0 24 24",
  width: 20,
  height: 20,
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.5,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
  "aria-hidden": true,
};

const statusSamples: { label: string; tone: Tone; icon: ReactNode }[] = [
  {
    label: "Présent",
    tone: "success",
    icon: (
      <svg {...iconProps}>
        <path d="M20 6 9 17l-5-5" />
      </svg>
    ),
  },
  {
    label: "Retard",
    tone: "warning",
    icon: (
      <svg {...iconProps}>
        <circle cx="12" cy="12" r="10" />
        <polyline points="12 6 12 12 16 14" />
      </svg>
    ),
  },
  {
    label: "Absent",
    tone: "danger",
    icon: (
      <svg {...iconProps}>
        <path d="M18 6 6 18" />
        <path d="m6 6 12 12" />
      </svg>
    ),
  },
  {
    label: "Justifié",
    tone: "info",
    icon: (
      <svg {...iconProps}>
        <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
        <path d="M14 2v6h6" />
        <path d="m9 15 2 2 4-4" />
      </svg>
    ),
  },
  {
    label: "Brouillon",
    tone: "neutral",
    icon: (
      <svg {...iconProps}>
        <path d="M17 3a2.85 2.83 0 1 1 4 4L7.5 20.5 2 22l1.5-5.5Z" />
        <path d="m15 5 4 4" />
      </svg>
    ),
  },
];

const palette = [
  { name: "brand-700", swatch: "bg-brand-700" },
  { name: "brand-600", swatch: "bg-brand-600" },
  { name: "brand-50", swatch: "bg-brand-50" },
  { name: "accent-500", swatch: "bg-accent-500" },
  { name: "neutral-950", swatch: "bg-neutral-950" },
  { name: "neutral-700", swatch: "bg-neutral-700" },
  { name: "neutral-500", swatch: "bg-neutral-500" },
  { name: "neutral-200", swatch: "bg-neutral-200" },
  { name: "neutral-100", swatch: "bg-neutral-100" },
  { name: "neutral-50", swatch: "bg-neutral-50" },
  { name: "surface", swatch: "bg-surface" },
  { name: "success-600", swatch: "bg-success-600" },
  { name: "warning-600", swatch: "bg-warning-600" },
  { name: "danger-600", swatch: "bg-danger-600" },
  { name: "info-600", swatch: "bg-info-600" },
  { name: "focus", swatch: "bg-focus" },
];

const typeScale = [
  {
    name: "display · 32/40",
    sample: "1 250,00 USD",
    className: "text-display font-semibold tabular",
  },
  {
    name: "heading · 24/32",
    sample: "Titre de page",
    className: "text-heading font-semibold",
  },
  {
    name: "title · 20/28",
    sample: "Titre de section",
    className: "text-title font-semibold",
  },
  {
    name: "body-lg · 18/28",
    sample: "Texte d'introduction",
    className: "text-body-lg",
  },
  {
    name: "body · 16/24",
    sample: "Corps et formulaires",
    className: "text-body",
  },
  {
    name: "small · 14/20",
    sample: "Tableaux denses, libellés secondaires",
    className: "text-small",
  },
  {
    name: "caption · 12/16",
    sample: "Métadonnées, aides, compteurs",
    className: "text-caption",
  },
  {
    name: "mono · 14/20",
    sample: "req_01J9Z6K4M2",
    className: "font-mono text-mono",
  },
];

const radiusSamples = [
  { label: "sm · 6 px", className: "rounded-sm" },
  { label: "md · 8 px", className: "rounded-md" },
  { label: "lg · 12 px", className: "rounded-lg" },
  { label: "elevation.1", className: "rounded-md shadow-elevation-1" },
  { label: "elevation.2", className: "rounded-md shadow-elevation-2" },
];

const buttonBase =
  "inline-flex min-h-11 items-center justify-center gap-2 rounded-md px-4 text-small font-semibold transition-colors md:min-h-10 disabled:pointer-events-none disabled:opacity-50";

function Card({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-4 rounded-md border border-neutral-200 bg-surface p-6">
      <h2 className="text-title font-semibold">{title}</h2>
      {children}
    </section>
  );
}

export default function Home() {
  return (
    <main className="min-h-screen bg-neutral-50 text-neutral-950">
      <div className="mx-auto flex w-full max-w-page flex-col gap-8 px-4 py-6 md:px-6 md:py-8">
        <header className="flex flex-col gap-2">
          <p className="text-caption font-medium text-neutral-700">
            Sprint S1 · US-19-01 — design system
          </p>
          <h1 className="text-heading font-semibold">
            SaaS de gestion d&apos;établissements scolaires
          </h1>
          <p className="max-w-reading text-body-lg text-neutral-700">
            Le socle web est en place et applique les tokens du design system :
            couleurs, typographie, espacements, rayons et élévations. Les
            parcours et écrans seront livrés au fil des sprints.
          </p>
        </header>

        <Card title="Statuts">
          <div className="flex flex-wrap gap-2">
            {statusSamples.map((status) => (
              <span
                key={status.label}
                className={`inline-flex h-6 items-center gap-1 rounded-sm px-2 text-caption font-medium ${toneClasses[status.tone]}`}
              >
                {status.icon}
                {status.label}
              </span>
            ))}
          </div>
          <p className="text-small text-neutral-700">
            Chaque statut combine une icône, un libellé et une couleur : la
            couleur ne porte jamais le sens à elle seule.
          </p>
        </Card>

        <div className="grid gap-6 lg:grid-cols-2">
          <Card title="Couleurs">
            <ul className="grid grid-cols-2 gap-3 sm:grid-cols-4">
              {palette.map((color) => (
                <li key={color.name} className="flex flex-col gap-1">
                  <span
                    className={`h-10 rounded-sm border border-neutral-200 ${color.swatch}`}
                  />
                  <span className="font-mono text-caption text-neutral-700">
                    {color.name}
                  </span>
                </li>
              ))}
            </ul>
          </Card>

          <Card title="Typographie">
            <ul className="flex flex-col gap-3">
              {typeScale.map((type) => (
                <li key={type.name} className="flex flex-col gap-1">
                  <span className="font-mono text-caption text-neutral-700">
                    {type.name}
                  </span>
                  <span className={type.className}>{type.sample}</span>
                </li>
              ))}
            </ul>
          </Card>

          <Card title="Actions">
            <div className="flex flex-wrap items-center gap-3">
              <button
                type="button"
                className={`${buttonBase} bg-brand-700 text-surface hover:bg-brand-600`}
              >
                Enregistrer
              </button>
              <button
                type="button"
                className={`${buttonBase} border border-neutral-200 bg-surface text-neutral-950 hover:bg-neutral-50`}
              >
                Annuler
              </button>
              <button
                type="button"
                className={`${buttonBase} bg-danger-600 text-surface hover:bg-danger-600/90`}
              >
                Supprimer
              </button>
              <button
                type="button"
                disabled
                className={`${buttonBase} bg-brand-700 text-surface`}
              >
                Désactivé
              </button>
            </div>
            <p className="text-small text-neutral-700">
              Cibles tactiles d&apos;au moins 44 px sur mobile, focus visible
              (anneau 3 px, décalage 2 px) et état désactivé explicite.
            </p>
          </Card>

          <Card title="Rayons et élévations">
            <div className="flex flex-wrap gap-4">
              {radiusSamples.map((sample) => (
                <span
                  key={sample.label}
                  className={`flex h-16 w-24 items-center justify-center border border-neutral-200 bg-surface px-2 text-center text-caption text-neutral-700 ${sample.className}`}
                >
                  {sample.label}
                </span>
              ))}
            </div>
            <p className="text-small text-neutral-700">
              Espacements sur la grille de 4 px (4, 8, 12, 16, 24, 32, 48) ;
              points de rupture 360, 768, 1024, 1280 et 1440 px.
            </p>
          </Card>
        </div>

        <footer className="border-t border-neutral-200 pt-4">
          <p className="text-caption text-neutral-700">{formatBuildVersion()}</p>
        </footer>
      </div>
    </main>
  );
}
