import { useContext } from "react";
import { StepUpContext } from "./step-up-context";
import type { StepUpContextValue } from "./step-up-context";

export function useStepUp(): StepUpContextValue {
  const context = useContext(StepUpContext);
  if (!context) {
    throw new Error("useStepUp must be used inside StepUpProvider");
  }
  return context;
}
