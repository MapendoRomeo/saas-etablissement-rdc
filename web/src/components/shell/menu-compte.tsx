"use client";

import * as React from "react";
import { useRouter } from "next/navigation";
import { useQueryClient } from "@tanstack/react-query";
import {
  BookOpenCheck,
  LogOut,
  MonitorSmartphone,
  ReceiptText,
  ShieldCheck,
  UserRound,
  type LucideIcon,
} from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { deconnecter } from "@/lib/api/auth";
import { purgerCachesLocaux } from "@/lib/auth/cache-local";
import { naviguerVers } from "@/lib/navigation";
import { entreesCompte } from "@/lib/navigation/plan";
import {
  choisirApparence,
  lireApparence,
  type Apparence,
} from "@/lib/session/apparence";
import { useSession } from "@/lib/session/session";
import { nomAffiche } from "@/lib/session/types";
import { formatBuildVersion } from "@/lib/version";

/** « MUKENDI Jean » → « MJ » ; « jean@… » → « J ». */
export function initiales(nom: string): string {
  const mots = nom.split("@")[0]!.split(/[\s._-]+/).filter(Boolean);
  return mots
    .slice(0, 2)
    .map((mot) => mot[0]!.toUpperCase())
    .join("");
}

/** Les notifications ont leur cloche dans la barre d'outils. */
const ICONES: Record<string, LucideIcon | undefined> = {
  "/compte": UserRound,
  "/compte/service": BookOpenCheck,
  "/compte/sessions": MonitorSmartphone,
  "/compte/fiches-de-paie": ReceiptText,
};

const APPARENCES: { valeur: Apparence; libelle: string }[] = [
  { valeur: "systeme", libelle: "Comme l'appareil" },
  { valeur: "clair", libelle: "Claire" },
  { valeur: "sombre", libelle: "Sombre" },
];

export function MenuCompte() {
  const session = useSession();
  const client = useQueryClient();
  const router = useRouter();
  const [apparence, setApparence] = React.useState<Apparence>("systeme");
  const [enSortie, setEnSortie] = React.useState(false);
  const nom = nomAffiche(session);
  const roles = session.roles.map((role) => role.name).join(", ");

  async function seDeconnecter() {
    if (enSortie) return;
    setEnSortie(true);
    try {
      await deconnecter();
    } finally {
      client.clear();
      purgerCachesLocaux();
      naviguerVers("/connexion");
    }
  }

  return (
    <DropdownMenu
      onOpenChange={(ouvert) => {
        if (ouvert) setApparence(lireApparence());
      }}
    >
      <DropdownMenuTrigger
        // Les initiales affichées font partie du nom : on peut les dicter.
        aria-label={`Compte de ${nom}, ${initiales(nom)}`}
        className="inline-flex size-11 items-center justify-center rounded-full transition-colors hover:bg-selection-nav/55 data-[state=open]:bg-selection-nav/55 lg:size-10"
      >
        <span
          aria-hidden="true"
          className="inline-flex size-8 items-center justify-center rounded-full bg-encre text-micro font-semibold text-sur-encre"
        >
          {initiales(nom)}
        </span>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-72">
        <div className="flex flex-col px-3 py-2">
          <span className="truncate text-small font-semibold">{nom}</span>
          {nom !== session.user.email ? (
            <span className="truncate text-caption text-texte-2">
              {session.user.email}
            </span>
          ) : null}
          {roles ? (
            <span className="text-caption text-texte-2">{roles}</span>
          ) : null}
        </div>
        <DropdownMenuSeparator />
        {entreesCompte(session).map(({ href, libelle }) => {
          const Icone = ICONES[href];
          if (!Icone) return null;
          return (
            <DropdownMenuItem key={href} onSelect={() => router.push(href)}>
              <Icone aria-hidden="true" strokeWidth={1.75} />
              {libelle}
            </DropdownMenuItem>
          );
        })}
        <DropdownMenuItem onSelect={() => naviguerVers("/mfa/configuration")}>
          <ShieldCheck aria-hidden="true" strokeWidth={1.75} />
          Double authentification
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        <DropdownMenuLabel>Apparence</DropdownMenuLabel>
        <DropdownMenuRadioGroup
          value={apparence}
          onValueChange={(valeur) => {
            choisirApparence(valeur as Apparence);
            setApparence(valeur as Apparence);
          }}
        >
          {APPARENCES.map(({ valeur, libelle }) => (
            <DropdownMenuRadioItem
              key={valeur}
              value={valeur}
              onSelect={(evenement) => evenement.preventDefault()}
            >
              {libelle}
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
        <DropdownMenuSeparator />
        <DropdownMenuItem
          disabled={enSortie}
          onSelect={(evenement) => {
            evenement.preventDefault();
            void seDeconnecter();
          }}
        >
          <LogOut aria-hidden="true" strokeWidth={1.75} />
          {enSortie ? "Déconnexion…" : "Se déconnecter"}
        </DropdownMenuItem>
        <p className="px-3 pt-1.5 pb-1 text-caption text-texte-3">
          {formatBuildVersion()}
        </p>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
