import type { Metadata } from "next";
import { ReglagesBulletins } from "@/features/reportcard/reglages-bulletins";

export const metadata: Metadata = {
  title: "Modèle de bulletin",
  description:
    "Réglez l'en-tête, les signatures et les échelles du bulletin de l'établissement.",
};

export default function ModeleBulletinPage() {
  return <ReglagesBulletins />;
}
