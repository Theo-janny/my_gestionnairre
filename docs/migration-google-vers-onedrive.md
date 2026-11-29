# Migration Google → OneDrive

Objectif : tout stocker sur OneDrive (abonnement 1 To), synchro automatique, vider les comptes Google
(aluisetyzeo@gmail.com et theo.janny10@gmail.com) sauf les documents partagés.
Téléphone : Android Samsung.

## Règle d'or

- **Rien n'est supprimé chez Google tant que tout n'est pas vérifié sur OneDrive.**
- Google Photos synchronise dans les deux sens : supprimer dans Google Photos supprime aussi du téléphone.
- L'envoi par l'appli OneDrive va dans un seul sens : supprimer du téléphone ne supprime pas de OneDrive.

## Étape 1 : Synchro automatique vers OneDrive ✅ (faite)

- **Galerie Samsung :** couper « Synchroniser avec OneDrive ». C'est une synchro dans les deux sens, à éviter.
  - Chemin : Galerie → ☰ → Paramètres.
- **Appli OneDrive sur le téléphone :** Moi → Paramètres → **Chargement de l'appareil photo** activé.
  - Activer « Inclure les vidéos ».
  - Ajouter si besoin captures d'écran et WhatsApp via « Sauvegarder d'autres dossiers ».
- **Batterie Samsung :** Paramètres → Applications → OneDrive → Batterie → **Non restreinte**.
  - Sans ce réglage, la synchro s'arrête en arrière-plan.
- **Google Photos :** photo de profil → Paramètres Photos → **Sauvegarde désactivée**.
- **PC :** OneDrive → Paramètres → Synchroniser et sauvegarder → Gérer la sauvegarde.
  - Cocher Bureau, Documents et Images.
- **À éviter :**
  - Ne jamais utiliser « Libérer de l'espace » dans Google Photos : ça supprime les photos du téléphone.
  - Regarder ses photos avec la Galerie Samsung plutôt qu'avec Google Photos.

## Étape 2 : Exporter l'existant avec Google Takeout (en cours)

À faire pour **chacun des deux comptes**, en commençant par le plus rempli. Pour savoir lequel, voir
one.google.com/storage.

1. Ouvrir **takeout.google.com** et vérifier le compte en haut à droite.
2. Cliquer sur **Tout désélectionner**.
3. Cocher **Drive**.
   - Dans « Plusieurs formats », choisir Documents → DOCX, Feuilles → XLSX, Présentations → PPTX.
4. Cocher **Google Photos** (tous les albums).
   - Optionnel : cocher **Mail** pour garder une copie des mails.
5. Cliquer sur **Étape suivante** et régler l'export :
   - Mode d'envoi : **Ajouter à OneDrive**
   - Fréquence : **Exporter une fois**
   - Type : **.zip**
   - Taille : **50 Go**
6. Cliquer sur **Associer des comptes et créer l'exportation**.
   - Se connecter à Microsoft, puis **Accepter**.
7. Attendre le mail de Google (de quelques heures à quelques jours).

## Étape 3 : Décompresser sur OneDrive

- Sur le PC, ouvrir le dossier OneDrive créé par Takeout.
- Prévoir environ **2× la taille des archives** en espace libre sur le disque.
- Extraire les archives :
  - les photos vers `Images\Google Photos` ;
  - les fichiers vers `Documents\Google Drive`.
- Supprimer ensuite les .zip.
- Faire un clic droit → **Libérer de l'espace** pour garder les fichiers seulement dans le cloud.
- Les fichiers `.json` à côté des photos sont les informations de Google. On peut les ignorer.

## Étape 4 : Vérifier

- Comparer le nombre de photos et de fichiers dans OneDrive avec ce qu'affiche Google.
- Vérifier quelques dossiers et albums à la main.

## Étape 5 : Couper et vider Google (seulement après vérification)

- **Couper la synchro sur le PC :** déconnecter ou désinstaller **Google Drive pour ordinateur**.
- **Photos et Drive :** supprimer, puis **vider la corbeille**. Sans ça, la place n'est pas libérée.
- **Gmail :** vider la place prise par les mails.
  - Chercher `larger:10M` et `has:attachment older_than:2y`.
  - Vider la Corbeille et les Spams.
- **Contrôler** sur one.google.com/storage.

## Documents partagés

- **Partagés avec moi :** ne comptent pas dans le quota. On n'y touche pas.
- **Partagés par moi :**
  - si on les déplace vers OneDrive, les autres perdent l'accès ;
  - les garder sur Google, ou les repartager depuis OneDrive.

## Plus tard (gestionnaire de mails)

- Vue « mails les plus lourds » par boîte, avec suppression vers la Corbeille, uniquement sur clic.
- Bouton « Ranger les Pubs ».
