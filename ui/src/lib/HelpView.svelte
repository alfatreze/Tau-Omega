<script lang="ts">
  // The help page: one short answer per task. Name buttons and pages exactly as they appear on screen.
  import { Button } from '@ui';
  export let feedbackOn = false;
  export let openFeedback: () => void = () => {};

  const TOPICS: { title: string; text: string[] }[] = [
    { title: 'Open a card', text: [
      'On the Card page, press Open card and choose your SD card. Opening a card changes nothing on it. Cards you used before are listed there.',
      'When you are done, eject the card from this computer before you take it out.' ] },
    { title: 'Install or update a core', text: [
      'Find a core in the Marketplace and press Install. You see what will be written first.',
      'Stars and player counts help you choose. Sort by Most played or Highest rated. They come from people who rate cores and share what they play; Tau Omega only reads them.',
      'The number beside Marketplace shows how many of your cores have an update. Some cores need an extra file, such as a BIOS, which you have to supply. On the Card page, BIOS and system files lists what is there and what is missing.' ] },
    { title: 'Add your games', text: [
      'In the Library, choose the folder with your games. Your files stay where they are.',
      'For a folder with all sorts of files, use Import, under Files & Imports. It sorts them, tells you why, and changes nothing until you confirm. You can undo an import later, under Past imports.',
      'If a file you know is a game does not show up, choose Show why under Files & Imports and say which system it is for.' ] },
    { title: 'Keep the library up to date', text: [
      'Press Rescan in the Library after you add, change or remove files. Only new and changed files are read, so it is quick.',
      'You can move and rename games in Finder or Explorer. After a rescan they keep their mods, patches and system, as long as they stay in the same library folder.',
      'If your games are on a drive that is not connected, Tau Omega keeps the list and asks you first. If something looks wrong, turn on Read every file again in Settings, Library, and rescan.' ] },
    { title: 'Decide what belongs on a card', text: [
      'On the Card page, open What belongs here and add collections, systems or single games. In the Library, Add to a card does the same. Nothing is sent yet.',
      'Review changes shows what would be added, replaced or removed. Only what you tick is done. Tau Omega never offers to remove a file it did not send, and it does not touch your saves.',
      'Put what matters most at the top. When a card is too small, Tau Omega suggests leaving out entries from the end.' ] },
    { title: 'Send games to a card', text: [
      'Open a game in the Library and choose Send to card, or tick several first. A game on several discs goes with all its discs.',
      'Under Send later you can choose games while the card is not plugged in. Tau Omega asks before it sends them when the card is back.',
      'You can stop a send at any time. The current file is finished, and the rest waits until you send it.',
      'Two cards with the same name are kept apart. If Tau Omega cannot tell whether a card is the one you chose games for, for example after you formatted it, it asks first.' ] },
    { title: 'Patch a game', text: [
      'Open a game and choose Patcher. The patch makes a new file, and your original stays as it is.' ] },
    { title: 'Make a collection', text: [
      'In the Library, open Collections. Add games by hand, or set rules and let the collection fill itself. Your files do not move.' ] },
    { title: 'Add music', text: [
      'Open a music core, such as Tau, and choose Music. Pick a folder on this computer, tick albums and press Start sync. Your own music files are never changed.',
      'To have Music in the main menu, go to Settings, Plugins.',
      'For lyrics on TAU 0.9, put a .lrc or .txt file next to a song, with the same name. It goes along when you sync.' ] },
    { title: 'Change favorites and playlists', text: [
      'Open TAU (0.9 or later) and choose Favorites. You see what you marked and the playlists you made on the Pocket, and you can change them.',
      'Each change is written to the card right away, after a copy is saved on this computer. To undo, choose Earlier copies and put one back.' ] },
    { title: 'Remove files and get them back', text: [
      'Library files you remove go to the Trash, under Files & Imports. You can restore them until you empty it.',
      'Files replaced or removed on a card are copied to a backup folder on this computer first. Activity shows where.' ] },
    { title: 'Back up your saves', text: [
      'Open a core, choose Saves and press Back up saves. Each copy keeps its date, and nothing on the card changes.',
      'To go back, choose Put back beside a copy. You see how each save differs from the one on the card and tick the ones you want. A copy made from one card can go on another card with the same core.' ] },
    { title: 'Other handhelds', text: [
      'In the Marketplace, under Devices, turn on Game Bub or DSpico. Then open that card as usual.' ] },
    { title: 'Bit, the assistant', text: [
      'Ask Bit to find games or prepare a card. It shows a list and waits for you to confirm.',
      'Bit works on this computer. If you choose an online service in Settings, it asks before it sends anything and tells you what it sends.' ] },
    { title: 'If something goes wrong', text: [
      'Open Activity, under Tools & settings. It shows what was finished, what stopped and where the backup is. If a send stopped, the rest is still waiting and you can send it again.' ] },
  ];
</script>

<section class="page help-page" aria-labelledby="help-page-title">
  <header class="help-head">
    <div>
      <p class="eyebrow">HELP</p>
      <h1 id="help-page-title">Using Tau Omega</h1>
      <p class="lede">Short answers to common tasks.</p>
    </div>
    {#if feedbackOn}
      <Button variant="ghost" on:click={openFeedback}>Send feedback…</Button>
    {/if}
  </header>

  <div class="help-cards">
    {#each TOPICS as t (t.title)}
      <article class="help-card">
        <h2>{t.title}</h2>
        {#each t.text as line}<p>{line}</p>{/each}
      </article>
    {/each}
    <article class="help-card">
      <h2>Keyboard</h2>
      <ul>
        <li><code>Cmd+J</code> or <code>Ctrl+J</code> opens Bit.</li>
        <li><code>I</code> shows or hides the details beside a core or game.</li>
        <li><code>Escape</code> closes what is open on top.</li>
      </ul>
    </article>
  </div>
</section>

<style>
  .help-page { display: grid; gap: 18px; align-content: start; }
  .help-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 16px; flex-wrap:wrap; }
  .help-cards { display: grid; gap: 14px; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); }
  .help-card { background: var(--bg-surface); border: 1px solid var(--border); border-radius: 12px; padding: 16px 18px; display: grid; gap: 8px; align-content: start; }
  .help-card h2 { margin: 0; font-size: 16px; color: var(--text); }
  .help-card p, .help-card li { margin: 0; font-size: 13px; color: var(--text-secondary); line-height: 1.55; }
  .help-card ul { margin: 4px 0 0; padding-left: 18px; display: grid; gap: 4px; }
  code { font-size: 11.5px; background: var(--bg-input); border-radius: 5px; padding: 1px 5px; color: var(--accent); }
</style>
