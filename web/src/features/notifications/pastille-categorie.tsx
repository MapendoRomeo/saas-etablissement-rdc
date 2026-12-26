import {
  Bell,
  BriefcaseBusiness,
  CalendarCheck,
  CreditCard,
  FileText,
  GraduationCap,
  Megaphone,
  ScrollText,
  ShieldCheck,
  Wallet,
  type LucideIcon,
} from "lucide-react";
import { APLATS, type Aplat } from "@/components/patterns/aplats";
import { cn } from "@/lib/utils";

/* Mêmes couleurs que les cahiers : l'argent est beurre, les notes lilas. */
const CATEGORIES: Record<string, { aplat: Aplat; icone: LucideIcon }> = {
  account: { aplat: "brume", icone: ShieldCheck },
  school: { aplat: "peche", icone: Megaphone },
  enrollment: { aplat: "ciel", icone: GraduationCap },
  attendance: { aplat: "menthe", icone: CalendarCheck },
  grades: { aplat: "lilas", icone: ScrollText },
  finance: { aplat: "beurre", icone: Wallet },
  staff: { aplat: "rose", icone: BriefcaseBusiness },
  documents: { aplat: "brume", icone: FileText },
  subscription: { aplat: "sauge", icone: CreditCard },
};

/** De quoi parle le message, et s'il reste à lire : un point sur la pastille. */
export function PastilleCategorie({
  categorie,
  nonLue,
}: {
  categorie: string;
  nonLue: boolean;
}) {
  const { aplat, icone: Icone } = CATEGORIES[categorie] ?? {
    aplat: "brume" as const,
    icone: Bell,
  };
  return (
    <span
      aria-hidden="true"
      className={cn(
        "relative inline-flex size-10 shrink-0 items-center justify-center rounded-md",
        APLATS[aplat],
      )}
    >
      <Icone strokeWidth={1.75} className="size-5 text-current" />
      {nonLue ? (
        <span className="absolute -top-1 -right-1 size-3 rounded-full border-2 border-fond bg-action" />
      ) : null}
    </span>
  );
}
