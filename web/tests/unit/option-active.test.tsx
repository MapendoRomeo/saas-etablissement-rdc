import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { MenuActions } from "@/components/patterns/menu-actions";
import { SelecteurRecherche } from "@/components/patterns/selecteur-recherche";
import { MenuCompte } from "@/components/shell/menu-compte";
import { RechercheGlobale } from "@/components/shell/recherche-globale";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { rendreEcran } from "../aide/ecran";

/**
 * L'option active d'un menu, d'une liste ou d'une recherche porte un trait plein
 * (US-19-02, US-19-05). Son contraste se calcule dans `jetons.test.ts`.
 */

/** Options qui montrent le trait, d'après les sélecteurs que Tailwind génère. */
const marquees = (role: "menuitem" | "menuitemradio" | "option") =>
  screen
    .queryAllByRole(role)
    .filter((option) =>
      option.matches(
        ".trait-actif, .data-\\[highlighted\\]\\:trait-actif[data-highlighted]",
      ),
    )
    .map((option) => option.textContent);

describe("option active, au clavier comme à la souris", () => {
  it("se voit dans un menu d'actions, en rouge sur celle qui détruit", async () => {
    const user = userEvent.setup();
    rendreEcran(
      <MenuActions
        libelle="Actions"
        actions={[
          { libelle: "Modifier" },
          { libelle: "Imprimer" },
          { libelle: "Archiver", destructive: true },
        ]}
      />,
    );
    await user.tab();
    await user.keyboard("{Enter}");
    expect(marquees("menuitem")).toEqual(["Modifier"]);
    await user.keyboard("{ArrowDown}");
    expect(marquees("menuitem")).toEqual(["Imprimer"]);

    const archiver = screen.getByRole("menuitem", { name: "Archiver" });
    await user.hover(archiver);
    expect(marquees("menuitem")).toEqual(["Archiver"]);
    expect(archiver).toHaveClass("data-[highlighted]:before:border-danger");
  });

  it("se voit dans le menu du compte, jusqu'aux choix d'apparence", async () => {
    const user = userEvent.setup();
    rendreEcran(<MenuCompte />);
    await user.tab();
    await user.keyboard("{Enter}");
    expect(marquees("menuitem")).toHaveLength(1);
    await user.keyboard("{End}");
    expect(marquees("menuitem")).toEqual(["Se déconnecter"]);
    await user.keyboard("{ArrowUp}");
    expect(marquees("menuitem")).toEqual([]);
    expect(marquees("menuitemradio")).toEqual(["Sombre"]);

    // L'apparence en cours a déjà le fond d'un choix fait : le trait s'y ajoute.
    const enCours = screen.getByRole("menuitemradio", { checked: true });
    await user.hover(enCours);
    expect(marquees("menuitemradio")).toEqual(["Comme l'appareil"]);
  });

  it("se voit dans une liste déroulante, même sur le choix déjà fait", async () => {
    const user = userEvent.setup();
    rendreEcran(
      <Select defaultValue="USD">
        <SelectTrigger aria-label="Devise">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="USD">Dollar</SelectItem>
          <SelectItem value="CDF">Franc</SelectItem>
        </SelectContent>
      </Select>,
    );
    await user.tab();
    await user.keyboard("{Enter}");
    expect(marquees("option")).toEqual(["Dollar"]);
    await user.keyboard("{ArrowDown}");
    expect(marquees("option")).toEqual(["Franc"]);
    await user.hover(screen.getByRole("option", { name: "Dollar" }));
    expect(marquees("option")).toEqual(["Dollar"]);
  });

  it("se voit dans un choix avec recherche", async () => {
    const user = userEvent.setup();
    rendreEcran(
      <SelecteurRecherche<string>
        options={["Kabeya", "Mukendi", "Ilunga"]}
        cleDe={(nom) => nom}
        libelleDe={(nom) => nom}
        valeur="Mukendi"
        surChangement={() => {}}
        aria-label="Élève"
      />,
    );
    await user.tab();
    await user.keyboard("{ArrowDown}");
    expect(marquees("option")).toEqual(["Kabeya"]);
    await user.keyboard("{ArrowDown}");
    expect(marquees("option")).toEqual(["Mukendi"]);
    await user.hover(screen.getByRole("option", { name: "Ilunga" }));
    expect(marquees("option")).toEqual(["Ilunga"]);
  });

  it("se voit dans la recherche globale", async () => {
    const user = userEvent.setup();
    rendreEcran(<RechercheGlobale />, { session: { is_owner: true } });
    await user.keyboard("{Control>}k{/Control}");
    const options = await screen.findAllByRole("option");
    expect(marquees("option")).toEqual([options[0]!.textContent]);
    await user.keyboard("{ArrowDown}");
    expect(marquees("option")).toEqual([options[1]!.textContent]);
    await user.hover(options[0]!);
    expect(marquees("option")).toEqual([options[0]!.textContent]);
  });
});
