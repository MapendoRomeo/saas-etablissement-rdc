import type { Metadata } from "next";
import { EcranBulletins } from "@/features/reportcard/ecran-bulletins";

export const metadata: Metadata = {
  title: "Bulletins",
  description:
    "Contrôlez, générez, relisez et publiez les bulletins d'une classe.",
};

export default function BulletinsPage() {
  return <EcranBulletins />;
}
