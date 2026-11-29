# Gestionnaire de mails

Outil personnel multi-utilisateur qui regroupe plusieurs boîtes mail, les trie automatiquement et prépare des réponses.

## Language

**Utilisateur**:
Une personne qui se connecte à l'interface avec son identifiant et son mot de passe, et qui possède ses propres boîtes mail.
_Avoid_: compte, user, profil

**Boîte mail**:
Une adresse mail rattachée à un Utilisateur, chez un fournisseur donné (Gmail, Outlook, serveur perso).
_Avoid_: compte mail, adresse, account

**Pub**:
Un mail jugé promotionnel ou indésirable par le tri, retiré de la vue principale mais toujours récupérable.
_Avoid_: spam, publicité, newsletter

**Catégorie**:
L'étiquette unique attribuée à un mail par le tri : Important, Perso, Factures/Admin, Notifications ou Pubs.
_Avoid_: label, tag, dossier

**Correction**:
La Catégorie qu'un Utilisateur attribue lui-même à un mail ; elle fait foi face au choix de l'IA et sert d'exemple pour les tris suivants.
_Avoid_: étiquette, label, annotation, feedback

**Correspondant**:
Une adresse à laquelle l'Utilisateur a déjà écrit depuis l'une de ses Boîtes mail ; un mail venant d'un Correspondant n'est jamais une Pub.
_Avoid_: contact, ami, destinataire connu

**Dossier Pubs**:
Le dossier, chez le fournisseur de la Boîte mail, où sont rangées les Pubs en attendant d'être récupérées ou purgées.
_Avoid_: corbeille, spam

**Machine IA**:
La machine qui fait tourner les modèles de langage, sollicitée pour trier et rédiger ; aujourd'hui le PC principal, demain allumée à la demande par le Serveur.
_Avoid_: PC, GPU, worker

**Serveur**:
La machine toujours allumée qui synchronise les Boîtes mail et sert l'interface ; aujourd'hui confondue avec la Machine IA.
_Avoid_: backend, NAS

**Synchro**:
Le passage qui récupère les nouveaux mails des Boîtes mail puis les trie ; chaque nuit à minuit, ou à la demande depuis l'interface.
_Avoid_: refresh, rafraîchissement, cycle, relève

**Adresse principale**:
La Boîte mail Gmail d'un Utilisateur dont l'agenda reçoit les Rendez-vous validés, et qui servira d'adresse d'envoi par défaut.
_Avoid_: compte principal, adresse par défaut, main

**Bloc-notes**:
La liste des Tâches d'un Utilisateur.
_Avoid_: todo, liste de tâches, pense-bête

**Tâche**:
Une action à faire, repérée par la Machine IA dans un mail (ajoutée d'office) ou notée à la main, éventuellement avec une échéance.
_Avoid_: todo, rappel, to-do

**Rendez-vous**:
Un événement daté repéré par la Machine IA dans un mail ; il reste une suggestion tant que l'Utilisateur ne l'a pas validé, et part alors dans l'agenda de l'Adresse principale.
_Avoid_: événement, RDV, meeting

**Brouillon suggéré**:
Une réponse préparée par l'IA, qui n'est jamais envoyée sans validation de l'Utilisateur.
_Avoid_: réponse auto, draft
