// The playground's example programs. All of them come from the interpreter's
// repository (github.com/ysxiaixsy/cmsc-124-rust): its README samples, its
// examples/ folder, and the hustle showcase with the orders it was written for.

import hustle from "../samples/hustle.trap?raw";
import orders from "../samples/orders.txt?raw";
import scope from "../samples/scope.trap?raw";
import closure from "../samples/closure.trap?raw";
import stash from "../samples/stash.trap?raw";
import sum from "../samples/sum.trap?raw";
import gas from "../samples/gas.trap?raw";
import receipt from "../samples/receipt.trap?raw";
import deal from "../samples/deal.trap?raw";
import controlFlow from "../samples/control_flow.trap?raw";
import functions from "../samples/functions.trap?raw";
import scopes from "../samples/scopes.trap?raw";

export interface Sample {
  id: string;
  title: string;
  /** file name shown above the editor */
  file: string;
  source: string;
  input: string;
}

const trim = (s: string) => s.replace(/\n$/, "");

export const SAMPLES: Sample[] = [
  { id: "hustle", title: "The hustle", file: "hustle.trap", source: trim(hustle), input: trim(orders) },
  { id: "scope", title: "Scope", file: "scope.trap", source: trim(scope), input: "" },
  { id: "closure", title: "Closures", file: "closure.trap", source: trim(closure), input: "" },
  { id: "stash", title: "The stash", file: "stash.trap", source: trim(stash), input: "" },
  // the README runs this one as `./run sum.trap < numbers.txt`; these lines stand in for that file
  { id: "sum", title: "Adding up input", file: "sum.trap", source: trim(sum), input: "12\n30\nforty\n\n8" },
  { id: "gas", title: "Gas", file: "gas.trap", source: trim(gas), input: "" },
  { id: "receipt", title: "Receipts", file: "receipt.trap", source: trim(receipt), input: "" },
  { id: "deal", title: "Run it back", file: "deal.trap", source: trim(deal), input: "" },
  { id: "control_flow", title: "Control flow", file: "control_flow.trap", source: trim(controlFlow), input: "" },
  { id: "functions", title: "Functions", file: "functions.trap", source: trim(functions), input: "" },
  { id: "scopes", title: "Nested scopes", file: "scopes.trap", source: trim(scopes), input: "" },
];

export const sampleById = (id: string | null): Sample | undefined => SAMPLES.find((s) => s.id === id);
