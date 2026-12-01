import React, { createContext, useContext, useState, useEffect, useCallback, useRef } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { useAuth, SCHOOL_CHANGED_EVENT } from './AuthContext';

export type AcademicYearStatus = 'PLANNED' | 'ACTIVE' | 'CLOSED' | 'ARCHIVED';

export interface AcademicYear {
  id: string;
  school_id: string;
  name: string;
  start_date: string | null;
  end_date: string | null;
  status: AcademicYearStatus;
  is_current: boolean;
}

interface YearContextType {
  years: AcademicYear[];
  selectedYear: AcademicYear | null;
  setSelectedYear: (year: AcademicYear) => void;
  refreshYears: () => Promise<void>;
  isLoading: boolean;
}

const YearContext = createContext<YearContextType | undefined>(undefined);

export const YearProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const [years, setYears] = useState<AcademicYear[]>([]);
  const [selectedYear, setSelectedYear] = useState<AcademicYear | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const { session, schoolId, rolesLoaded, initialSyncDone, isSyncing } = useAuth();
  const pollCountRef = useRef(0);

  const refreshYears = useCallback(async () => {
    if (!session?.user?.id || !schoolId) {
      setYears([]);
      setSelectedYear(null);
      return;
    }
    if (!rolesLoaded) return;

    setIsLoading(true);
    try {
      const data: AcademicYear[] = await invoke('get_academic_years', { schoolId });
      setYears(data);

      // Si aucune année n'est sélectionnée (ou si l'année sélectionnée n'appartient pas à l'école courante),
      // on sélectionne l'année is_current = true en priorité, puis status = ACTIVE, puis la première disponible
      setSelectedYear(prev => {
        if (prev && prev.school_id === schoolId && data.some(y => y.id === prev.id)) return prev;
        return data.find(y => y.is_current) || data.find(y => y.status === 'ACTIVE') || data[0] || null;
      });
    } catch (error) {
      console.error('Erreur lors du chargement des années académiques:', error);
    } finally {
      setIsLoading(false);
    }
  }, [session?.user?.id, schoolId, rolesLoaded]);

  // Chargement initial ou changement de session / établissement / rôles / fin de synchronisation
  useEffect(() => {
    refreshYears();
  }, [refreshYears, initialSyncDone]);

  // Écoute des événements de synchronisation, validation de licence et changement d'établissement
  useEffect(() => {
    const handler = () => {
      refreshYears();
    };
    window.addEventListener('orion:sync-completed', handler);
    window.addEventListener('orion:license-validated', handler);
    window.addEventListener(SCHOOL_CHANGED_EVENT, handler);
    return () => {
      window.removeEventListener('orion:sync-completed', handler);
      window.removeEventListener('orion:license-validated', handler);
      window.removeEventListener(SCHOOL_CHANGED_EVENT, handler);
    };
  }, [refreshYears]);

  // Si aucune année n'est encore disponible (les données sont en cours d'application depuis l'inbox),
  // retenter périodiquement pendant la synchronisation initiale
  useEffect(() => {
    if (years.length > 0 || !schoolId || !session?.user?.id) {
      pollCountRef.current = 0;
      return;
    }

    const timer = setInterval(() => {
      pollCountRef.current += 1;
      if (pollCountRef.current > 15) {
        clearInterval(timer);
        return;
      }
      refreshYears();
    }, 2500);

    return () => clearInterval(timer);
  }, [years.length, schoolId, session?.user?.id, isSyncing, refreshYears]);

  return (
    <YearContext.Provider value={{ years, selectedYear, setSelectedYear, refreshYears, isLoading }}>
      {children}
    </YearContext.Provider>
  );
};

export const useYear = () => {
  const context = useContext(YearContext);
  if (context === undefined) {
    throw new Error('useYear must be used within a YearProvider');
  }
  return context;
};
