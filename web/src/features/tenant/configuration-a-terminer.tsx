"use client";

import {
  LigneListe,
  ListeGroupee,
} from "@/components/patterns/liste-groupee";
import {
  etapesATraiter,
  precisionEtape,
  useMiseEnService,
} from "@/features/tenant/etapes-configuration";
import { useSession } from "@/lib/session";

/**
 * Rappel de l'accueil tant que l'école n'est pas configurée : les prochaines
 * étapes et le lien vers l'assistant. Ne rend rien si la configuration est
 * terminée, si le rôle ne la consulte pas, ou pendant la lecture : l'accueil
 * l'affiche sans condition, en tête de page.
 */
export function ConfigurationATerminer({ className }: { className?: string }) {
  const session = useSession();
  const { data } = useMiseEnService();
  if (!data || data.completed) return null;

  const terminees = data.steps.filter((etape) => etape.done).length;
  return (
    <ListeGroupee titre="Configuration à terminer" className={className}>
      {etapesATraiter(data.steps, session)
        .slice(0, 3)
        .map((etape) => (
          <LigneListe
            key={etape.code}
            titre={etape.label}
            detail={precisionEtape(etape, data.steps)}
            href={etape.href}
          />
        ))}
      <LigneListe
        titre="Toutes les étapes"
        valeur={`${terminees} sur ${data.steps.length}`}
        href="/configuration"
      />
    </ListeGroupee>
  );
}
