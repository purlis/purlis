// PROTOTYPE (#10888), throwaway: never merged. Answers for the surfaces past the first frame.
import type { Size } from "./world";
import { vaults } from "./world";

type Args = Record<string, unknown>;

export const answers = (size: Size): Record<string, (args: Args) => unknown> => ({
  vault_list: () => (size.noise ? vaults : vaults.slice(0, 1)),
});
