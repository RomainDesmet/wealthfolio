import i18n from "i18next";
import { beforeAll, describe, expect, it } from "vitest";

import enAlerts from "@/i18n/locales/en/alerts.json";
import frAlerts from "@/i18n/locales/fr/alerts.json";
import frGoals from "@/i18n/locales/fr/goals.json";

import type { Alert } from "../types";
import { alertText, type AlertFormatters } from "./alert-text";

const fr = new Intl.NumberFormat("fr-FR", { style: "currency", currency: "EUR" });
const frRound = new Intl.NumberFormat("fr-FR", {
  style: "currency",
  currency: "EUR",
  maximumFractionDigits: 0,
});
// Narrow no-break spaces become plain spaces, so the expectations read as typed.
const plain = (text: string) => text.replace(/[\u202f\u00a0]/g, " ").replace(/\u2212/g, "-");

const FR: AlertFormatters = {
  amount: (value) => plain(fr.format(value)),
  roundAmount: (value) => plain(frRound.format(value)),
  percent: (fraction) =>
    plain(new Intl.NumberFormat("fr-FR", { style: "percent" }).format(fraction)),
  ratio: (value) =>
    new Intl.NumberFormat("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(
      value,
    ),
  date: (day) =>
    new Date(`${day}T12:00:00Z`).toLocaleDateString("fr-FR", { day: "numeric", month: "long" }),
  month: (month) =>
    new Date(`${month}-15T12:00:00Z`).toLocaleDateString("fr-FR", {
      month: "long",
      year: "numeric",
    }),
};

function alert(overrides: Partial<Alert>): Alert {
  return {
    id: "x",
    kind: "low_balance",
    severity: "ERROR",
    code: "below_zero",
    subject: "Compte courant",
    figure: 0,
    unit: "amount",
    currency: "EUR",
    link: "/",
    message: "",
    watchValue: 0,
    ...overrides,
  };
}

describe("alertText in French", () => {
  beforeAll(() => {
    i18n.addResourceBundle("fr", "alerts", frAlerts, true, true);
    i18n.addResourceBundle("fr", "goals", frGoals, true, true);
  });
  const t = () => i18n.getFixedT("fr");

  it("words a balance going below zero as the forecast says it", () => {
    const text = alertText(t(), alert({ figure: -240.5, reference: 0, date: "2027-03-12" }), FR);
    expect(plain(text.title)).toBe("Le compte Compte courant passerait sous 0 € vers le 12 mars");
    expect(plain(text.detail)).toBe("Solde prévu au plus bas : -240,50 €");
  });

  it("words unusual spending with the ratio to the median", () => {
    const text = alertText(
      t(),
      alert({
        kind: "unusual_spending",
        severity: "WARNING",
        code: "above_median",
        subject: "Loisirs",
        figure: 450,
        reference: 200,
        month: "2026-11",
      }),
      FR,
    );
    expect(plain(text.title)).toBe("Dépenses « Loisirs » inhabituelles en novembre 2026");
    expect(plain(text.detail)).toBe(
      "450,00 €, soit 2,3 × la médiane des 12 mois précédents (200,00 €)",
    );
  });

  it("names a goal's status as the goals screen does", () => {
    const text = alertText(
      t(),
      alert({ kind: "goal_compromised", code: "compromised", subject: "Voyage", figure: 64 }),
      FR,
    );
    expect(plain(text.title)).toBe("Objectif « Voyage » : Compromis");
    expect(plain(text.detail)).toBe("Projection à 64 % de la cible à sa date");
  });

  it("tells a nearly full limit from a full one", () => {
    const base = {
      kind: "envelope_nearly_full" as const,
      subject: "PEA",
      reference: 1000,
      detail: "2026",
    };
    expect(
      plain(alertText(t(), alert({ ...base, code: "nearly_full", figure: 920 }), FR).title),
    ).toBe("Plafond « PEA » utilisé à 92 %");
    expect(plain(alertText(t(), alert({ ...base, code: "full", figure: 1000 }), FR).title)).toBe(
      "Plafond « PEA » atteint (100 %)",
    );
  });

  it("keeps the masked amounts masked", () => {
    const hidden: AlertFormatters = { ...FR, amount: () => "••••" };
    const text = alertText(
      t(),
      alert({
        kind: "large_debit",
        code: "above_usual",
        figure: 900,
        reference: 120,
        date: "2027-03-02",
      }),
      hidden,
    );
    expect(plain(text.title)).toBe("Débit inhabituel de •••• sur Compte courant");
    expect(plain(text.detail)).not.toMatch(/\d{3}/);
  });
});

describe("alert wording", () => {
  const flatten = (value: unknown): string[] =>
    typeof value === "string"
      ? [value]
      : Object.values(value as Record<string, unknown>).flatMap(flatten);

  it("informs and never advises, in French and English", () => {
    for (const text of flatten(frAlerts)) expect(text).not.toMatch(/devriez|devez|conseill/i);
    for (const text of flatten(enAlerts)) expect(text).not.toMatch(/\bshould\b|\bmust\b|advise/i);
  });
});
