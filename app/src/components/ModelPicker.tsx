import Picker from "./Picker";

interface Props {
  /** The list's name for screen readers: "Amp model". */
  name: string;
  models: string[];
  value: number;
  disabled: boolean;
  onPick: (model: number) => void;
}

/** The model name as a button that opens the list of models. */
export default function ModelPicker({ name, models, value, disabled, onPick }: Props) {
  const items = models.map((label, i) => ({ value: i, label, number: String(i + 1).padStart(2, "0") }));
  return <Picker name={name} items={items} value={value} text={models[value] ?? `Model ${value + 1}`} disabled={disabled} onPick={onPick} />;
}
