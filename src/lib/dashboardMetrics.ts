export interface WeekDayInfo {
  /** 0 = Lundi .. 5 = Samedi, 6 = Dimanche (même convention que timetable_slots) */
  dayOfWeek: number;
  shortLabel: string;
  letterLabel: string;
  fullLabel: string;
  dateNumber: number;
  isToday: boolean;
  isWeekendRest: boolean;
}

export interface SlotDefinition {
  slotIndex: number;
  label: string;
  timeRange: string;
  shortHour: string;
}

export const TIMETABLE_SLOT_DEFS: SlotDefinition[] = [
  { slotIndex: 0, label: '1H', timeRange: '07:30 - 08:30', shortHour: '07:30' },
  { slotIndex: 1, label: '2H', timeRange: '08:30 - 09:30', shortHour: '08:30' },
  { slotIndex: 2, label: '3H', timeRange: '09:30 - 10:30', shortHour: '09:30' },
  { slotIndex: 3, label: '4H', timeRange: '10:45 - 11:45', shortHour: '10:45' },
  { slotIndex: 4, label: '5H', timeRange: '11:45 - 12:45', shortHour: '11:45' },
  { slotIndex: 5, label: '6H', timeRange: '15:00 - 16:00', shortHour: '15:00' },
  { slotIndex: 6, label: '7H', timeRange: '16:00 - 17:00', shortHour: '16:00' },
];

const WEEK_DAYS_META = [
  { dayOfWeek: 0, shortLabel: 'Lun', letterLabel: 'L', fullLabel: 'Lundi', isWeekendRest: false },
  { dayOfWeek: 1, shortLabel: 'Mar', letterLabel: 'M', fullLabel: 'Mardi', isWeekendRest: false },
  { dayOfWeek: 2, shortLabel: 'Mer', letterLabel: 'M', fullLabel: 'Mercredi', isWeekendRest: false },
  { dayOfWeek: 3, shortLabel: 'Jeu', letterLabel: 'J', fullLabel: 'Jeudi', isWeekendRest: false },
  { dayOfWeek: 4, shortLabel: 'Ven', letterLabel: 'V', fullLabel: 'Vendredi', isWeekendRest: false },
  { dayOfWeek: 5, shortLabel: 'Sam', letterLabel: 'S', fullLabel: 'Samedi', isWeekendRest: false },
  { dayOfWeek: 6, shortLabel: 'Dim', letterLabel: 'D', fullLabel: 'Dimanche', isWeekendRest: true },
] as const;

/** Convertit Date.getDay() (0=Dim..6=Sam) vers notre index 0=Lun..6=Dim. */
export function jsDayToSchoolDayIndex(date: Date): number {
  const jsDay = date.getDay();
  return jsDay === 0 ? 6 : jsDay - 1;
}

/** Retourne les 7 jours de la semaine contenant `referenceDate` (Lundi → Dimanche). */
export function getCurrentSchoolWeek(referenceDate: Date = new Date()): WeekDayInfo[] {
  const todayIdx = jsDayToSchoolDayIndex(referenceDate);
  const monday = new Date(
    referenceDate.getFullYear(),
    referenceDate.getMonth(),
    referenceDate.getDate() - todayIdx,
  );

  return WEEK_DAYS_META.map((meta, offset) => {
    const d = new Date(monday.getFullYear(), monday.getMonth(), monday.getDate() + offset);
    return {
      dayOfWeek: meta.dayOfWeek,
      shortLabel: meta.shortLabel,
      letterLabel: meta.letterLabel,
      fullLabel: meta.fullLabel,
      dateNumber: d.getDate(),
      isToday: offset === todayIdx,
      isWeekendRest: meta.isWeekendRest,
    };
  });
}

export function formatMonthYearFr(referenceDate: Date = new Date()): string {
  const raw = new Intl.DateTimeFormat('fr-FR', { month: 'long', year: 'numeric' }).format(
    referenceDate,
  );
  return raw.charAt(0).toUpperCase() + raw.slice(1);
}

export function formatCurrencyCompact(amount: number): string {
  return `${Math.round(amount).toLocaleString('fr-FR')} F`;
}

export interface DonutMetric {
  title: string;
  primaryLabel: string;
  primaryPercent: number;
  secondaryLabel: string;
  secondaryPercent: number;
  caption: string;
  mode: 'finance' | 'gender' | 'empty';
}

export function buildDashboardDonutMetric(params: {
  totalDue?: number | null;
  totalPaid?: number | null;
  girls?: number | null;
  boys?: number | null;
  totalStudents?: number | null;
}): DonutMetric {
  const due = Number(params.totalDue ?? 0);
  const paid = Number(params.totalPaid ?? 0);
  if (due > 0) {
    const primaryPercent = Math.max(0, Math.min(100, Math.round((paid / due) * 100)));
    const secondaryPercent = Math.max(0, 100 - primaryPercent);
    return {
      title: 'Recouvrement',
      primaryLabel: 'Encaissé',
      primaryPercent,
      secondaryLabel: 'Restant',
      secondaryPercent,
      caption: `${formatCurrencyCompact(paid)} / ${formatCurrencyCompact(due)}`,
      mode: 'finance',
    };
  }

  const girls = Number(params.girls ?? 0);
  const boys = Number(params.boys ?? 0);
  const genderedTotal = girls + boys;
  if (genderedTotal > 0) {
    const girlsPct = Math.round((girls / genderedTotal) * 100);
    const boysPct = Math.max(0, 100 - girlsPct);
    return {
      title: 'Répartition élèves',
      primaryLabel: 'Filles',
      primaryPercent: girlsPct,
      secondaryLabel: 'Garçons',
      secondaryPercent: boysPct,
      caption: `${girls} fille(s) · ${boys} garçon(s)`,
      mode: 'gender',
    };
  }

  const totalStudents = Number(params.totalStudents ?? 0);
  return {
    title: 'Répartition élèves',
    primaryLabel: 'Filles',
    primaryPercent: 0,
    secondaryLabel: 'Garçons',
    secondaryPercent: 0,
    caption: totalStudents > 0 ? `${totalStudents} élève(s) sans genre renseigné` : 'Aucune donnée',
    mode: 'empty',
  };
}

const ACTIVE_CARD_TONES = [
  { bg: 'bg-[#94e7f4]', border: 'border-[#6ad9eb]', text: 'text-slate-900', sub: 'text-slate-700' },
  { bg: 'bg-[#eef680]', border: 'border-[#dfe862]', text: 'text-slate-900', sub: 'text-slate-700' },
  { bg: 'bg-[#dfd8ff]', border: 'border-[#c7bcf7]', text: 'text-slate-900', sub: 'text-slate-700' },
  { bg: 'bg-[#bbf7d0]', border: 'border-[#86efac]', text: 'text-slate-900', sub: 'text-slate-700' },
];

export function getTimetableBlockStyle(slotIndex: number, isHighlightedDay: boolean) {
  if (!isHighlightedDay) {
    return {
      bg: 'bg-slate-100/85',
      border: 'border-slate-200/70',
      text: 'text-slate-600',
      sub: 'text-slate-400',
    };
  }
  return ACTIVE_CARD_TONES[Math.abs(slotIndex) % ACTIVE_CARD_TONES.length];
}
