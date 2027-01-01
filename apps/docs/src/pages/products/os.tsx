import { Soon } from './soon';

/** Only what is decided: that it comes, and that it gets a kernel of its own. */
export default function Os() {
  return (
    <Soon
      name="Auris OS"
      text="An operating system with a kernel of its own. For small devices, there is Auris Micro OS today."
      links={[
        ['Explore Auris Micro OS', '/micro-os'],
        ['Read the docs', '/docs'],
      ]}
    />
  );
}
