# Contacts changelog

## 0.3.0 (not released yet)

- A picture can be dragged from a web browser or the file manager onto the picture in the form.
- The place that takes a drop is marked while you drag.
- Drag a contact from the list into another app to give it the card, or the name, phone numbers and email
  addresses as text.
- Saving a contact sends only its own picture to the account.

## 0.2.4 (2026-12-30)

- Buttons and spacing follow the density set in COSMIC.
- The search and back buttons at the top are shown whole.
- The name fields of the edit form keep their full height.
- Sign in, Change picture and Remove picture are buttons.

## 0.2.3 (2026-12-28)

- **+ New** is at the top of the list now.

## 0.2.2 (2026-12-27)

- People are sorted by last name unless you choose first name in Settings.
- Settings, keyboard shortcuts and About open beside the list and the card when the window has room.
- The sidebar looks like those of the COSMIC apps. Enter and Space open the row you are on.
- In a narrow window the search is a magnifier in the header. Esc clears the search, and Esc again closes it.
- **Search…** is now in the Edit menu, and **Show sidebar** has a check mark.
- A sidebar you hid stays hidden when the window gets narrower and wider again.
- Rows have the corners you chose in the COSMIC settings.
- Names too long for the list end in an ellipsis.
- **Person** and **Company** are no longer cut off in a narrow window.
- About has a link to send feedback.
- A new icon. Your settings and a pin in the dock come along.
- An address book that is still connecting no longer shows the read-only lock.
- **Add** is gray until a new contact has something in it.
- The package installs Online Accounts, so adding an account needs no extra step.
- The import dialog counts contacts, not cards.
- While you type a search, the first result is selected and the top of the list shows. After clearing it, or changing
  books, the list scrolls to the open contact.
- After you delete a contact, the next one is selected. A held **Delete** key or a double click on the button deletes
  one contact only.
- Menu entries that can do nothing are gray, and **Undo** and **Redo** say what they will take back.
- Closing the window right after undoing **Add** removes the contact all the same.
- Deleting while offline is refused at once, instead of saying **Deleted** and bringing the contact back later.
- **Undo** and **Redo** keep a new contact's picture, and their messages say what they did. A contact that cannot
  be brought back is kept as a draft.
- The address book on this computer is called **This computer**. New contacts and imports go to your online
  account's book unless you chose otherwise, and the book you chose for a saved contact is remembered.
- Importing a file again no longer doubles your contacts: a contact that adds nothing to one already there, or to
  another in the file, is left out. The message after an import has **Undo**, which removes what it added and puts back
  what it replaced. Contacts changed since the import are kept as they are, and the message says how many. An **Undo** cut off by closing the window is finished at the next start.
- **Replace with the file's version** only writes over the same contact as before, never over someone with the same
  name, and keeps the picture, groups and notes the file does not have.
- **Add** and **Save** stay on with a date that has no month or day, and say what is missing under it.
- A field you add gets the cursor and is scrolled into view, and a second phone or email gets its own label.
- Leaving an edit for another contact says **Changes not saved**, with **Save**.
- **New** inside a group puts the contact in that group.
- Name and address inputs keep their labels while they hold text. **Title** before a name is now **Prefix**.
- **Undo** brings back a deleted contact also after its message is gone, until you close the app.
- In a narrow window the menu stays in the header while a contact is shown.
- With several numbers or addresses and none marked preferred, **Call**, **Message** and **Email** ask which.
- The empty page says how to get contacts in, with **Accounts…** and **Import…**.
- A right click on a contact offers Edit, Email, Copy, Export and Delete. **Email** is also in the Edit menu.
- **Unsaved changes** no longer counts the contact you are editing.
- **Email** has an envelope icon and **Message** a speech bubble.
- Email and address captions say which they are: **Home email**, **Work address**.
- The selected row keeps only the last name bold.
- A contact known only by a number shows the person picture, not digits.
- The offline mark is a plain symbol like the other marks.
- The letters at the edge stay above the message at the bottom when there is room.
- The label and add-field menus open inside the contact pane.
- A mailing list can be deleted and written to as a whole, and its addresses can be clicked.
- The app opens with the contact that was selected when it closed.
- **Copy** (Ctrl+C) replaces **Copy as vCard**: pasted into an email or a note, a contact is readable text now. Apps that
  know vCards still get the whole card.
- On Fedora, the command offered for installing Online Accounts uses dnf, not apt.
- Messages in plain words.

## 0.2.1 (2026-12-26)

- Keeps running when its log cannot be written.
- Double-clicking an entry in a menu no longer closes the app.
- Menus open on every click, also right after you used or closed another one. Esc closes an open menu.
- When an online account needs you to sign in again, a bar across the window says so and what to do. A note also
  shows while you edit one of its contacts. You can close the bar.
- The message with **Undo** goes away once you have used it, and each message undoes what it names.
- A new contact starts with empty phone and email fields, and the button says **Add** or **Save**.
- **Cancel** and Esc discard your changes at once, with **Undo**. If you choose another contact, your draft is kept
  and a message says so.
- A birthday or date is saved only when you pick both the month and the day. Adding the field no longer saves
  January 1.
- Phone and other labels read as people write them: iPhone, Mobile, Work fax. A label you typed stays as typed.
- Esc closes only what is on top, and Enter presses the main button of a dialog.
- Each contact, and the edit form, opens at the top.
- When you cut a picture to fit, you see a round preview, and the arrow keys move it. The chosen picture shows
  round in the form too.
- Importing is simpler: pick the address book, and whether to keep or replace contacts you already have. When
  everything is imported, a short message says so.
- The package now includes the licenses of the fonts built into the app.

## 0.2.0 (2026-12-22)

- Add, edit and delete contacts, with pictures and groups, and undo.
- Unsaved changes are kept as drafts, also when a save is refused or the contact changed elsewhere.
- Import vCard files, and export or copy a contact as a vCard.
- A new layout for the list and the card, and panes that can be resized.
- An Accounts entry opens Online Accounts.
- A list of keyboard shortcuts and an About page in the View menu.

## 0.1.0 (2026-12-19)

- First release. Shows and searches the contacts in your online accounts and on your computer, without changing them.
