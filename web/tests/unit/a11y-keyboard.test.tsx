import * as React from "react";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { DataTable, type DataTableColumnDef } from "@/components/patterns/data-table";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";

/**
 * Validation clavier et lecteur d'écran (US-19-04.d) :
 * parcours clavier de bout en bout et sémantique ARIA vérifiée par Testing
 * Library. Voir docs/ux/design-system-states.md pour la matrice des états et
 * le protocole de vérification manuelle NVDA / VoiceOver.
 */

function DialogA11yHarness() {
  const [open, setOpen] = React.useState(false);
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button>Ouvrir les paramètres</Button>
      </DialogTrigger>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Paramètres de l&apos;établissement</DialogTitle>
          <DialogDescription>
            Modifiez le nom affiché sur les bulletins.
          </DialogDescription>
        </DialogHeader>
        <Input aria-label="Nom de l'établissement" defaultValue="École Demo" />
        <DialogFooter>
          <Button variant="secondary" onClick={() => setOpen(false)}>
            Annuler
          </Button>
          <Button onClick={() => setOpen(false)}>Enregistrer</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

describe("Clavier — dialogues et restitution du focus", () => {
  it("piège le focus (Tab/Shift+Tab), ferme avec Échap et restitue le focus au déclencheur", async () => {
    const user = userEvent.setup();
    render(<DialogA11yHarness />);

    const trigger = screen.getByRole("button", {
      name: "Ouvrir les paramètres",
    });
    await user.click(trigger);

    const dialog = await screen.findByRole("dialog", {
      name: "Paramètres de l'établissement",
    });
    await waitFor(() =>
      expect(
        dialog === document.activeElement ||
          dialog.contains(document.activeElement),
      ).toBe(true),
    );

    for (let index = 0; index < 6; index += 1) {
      await user.tab();
      expect(dialog.contains(document.activeElement)).toBe(true);
    }
    for (let index = 0; index < 4; index += 1) {
      await user.tab({ shift: true });
      expect(dialog.contains(document.activeElement)).toBe(true);
    }

    await user.keyboard("{Escape}");
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("active le bouton avec Entrée et Espace", async () => {
    const user = userEvent.setup();
    const onClick = vi.fn();
    render(<Button onClick={onClick}>Enregistrer</Button>);

    const button = screen.getByRole("button", { name: "Enregistrer" });
    button.focus();
    await user.keyboard("{Enter}");
    await user.keyboard(" ");
    expect(onClick).toHaveBeenCalledTimes(2);
  });
});

describe("Clavier — contrôles de formulaire", () => {
  it("bascule Checkbox et Switch avec Espace", async () => {
    const user = userEvent.setup();
    render(
      <>
        <Checkbox aria-label="Élève présent" />
        <Switch aria-label="Notifications actives" />
      </>,
    );

    const checkbox = screen.getByRole("checkbox", { name: "Élève présent" });
    checkbox.focus();
    await user.keyboard(" ");
    expect(checkbox).toHaveAttribute("aria-checked", "true");

    const toggle = screen.getByRole("switch", {
      name: "Notifications actives",
    });
    toggle.focus();
    await user.keyboard(" ");
    expect(toggle).toHaveAttribute("aria-checked", "true");
  });

  it("déplace la sélection d'un RadioGroup avec les flèches", async () => {
    const user = userEvent.setup();
    render(
      <RadioGroup aria-label="Devise" defaultValue="USD">
        <RadioGroupItem value="USD" aria-label="USD" />
        <RadioGroupItem value="CDF" aria-label="CDF" />
      </RadioGroup>,
    );

    const usd = screen.getByRole("radio", { name: "USD" });
    const cdf = screen.getByRole("radio", { name: "CDF" });
    usd.focus();
    await user.keyboard("{ArrowDown>}");
    await waitFor(() => expect(cdf).toHaveFocus());
    await user.keyboard("{/ArrowDown}");

    expect(cdf).toHaveAttribute("aria-checked", "true");
    expect(usd).toHaveAttribute("aria-checked", "false");
  });

  it("ouvre et sélectionne une option d'un Select au clavier", async () => {
    const user = userEvent.setup();
    render(
      <Select defaultValue="USD">
        <SelectTrigger aria-label="Devise">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="USD">USD — Dollar américain</SelectItem>
          <SelectItem value="CDF">CDF — Franc congolais</SelectItem>
        </SelectContent>
      </Select>,
    );

    const trigger = screen.getByRole("combobox", { name: "Devise" });
    trigger.focus();
    await user.keyboard("{Enter}");
    expect(await screen.findByRole("option", { name: /CDF/ })).toBeInTheDocument();
    expect(trigger).toHaveAttribute("aria-expanded", "true");

    await user.keyboard("{ArrowDown}{Enter}");
    await waitFor(() => {
      expect(trigger).toHaveTextContent("CDF — Franc congolais");
    });
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
  });
});

describe("Clavier — DataTable", () => {
  type Student = { id: string; name: string; amount: number };
  const students: Student[] = [
    { id: "1", name: "MUKENDI KABEYA Jean", amount: 120 },
    { id: "2", name: "ILUNGA MUTEBA Alice", amount: 80 },
  ];
  const columns: DataTableColumnDef<Student>[] = [
    { accessorKey: "name", header: "Élève" },
    { accessorKey: "amount", header: "Montant" },
  ];

  it("trie avec Entrée et sélectionne une ligne avec Espace", async () => {
    const user = userEvent.setup();
    render(
      <DataTable
        columns={columns}
        data={students}
        caption="Élèves"
        enableSelection
      />,
    );

    const sortButton = screen.getByRole("button", { name: "Élève" });
    sortButton.focus();
    await user.keyboard("{Enter}");
    expect(screen.getByRole("columnheader", { name: "Élève" })).toHaveAttribute(
      "aria-sort",
      "ascending",
    );

    const checkbox = screen.getByRole("checkbox", {
      name: "Sélectionner la ligne 1",
    });
    checkbox.focus();
    await user.keyboard(" ");
    expect(checkbox).toHaveAttribute("aria-checked", "true");
    expect(screen.getByText("Sélection : 1")).toBeInTheDocument();
  });

  it("expose caption, en-têtes scope col et résumé accessible", () => {
    render(
      <DataTable
        columns={columns}
        data={students}
        caption="Liste des élèves"
        entityLabel="élève"
      />,
    );

    const table = screen.getByRole("table", { name: "Liste des élèves" });
    const headers = within(table).getAllByRole("columnheader");
    expect(headers).toHaveLength(2);
    for (const header of headers) {
      expect(header).toHaveAttribute("scope", "col");
    }
    expect(screen.getByText("2 élèves")).toBeInTheDocument();
  });
});
