import { createContext, useContext } from "react";

export const CloudContext = createContext(null);
export const useCloudSync = () => useContext(CloudContext);
