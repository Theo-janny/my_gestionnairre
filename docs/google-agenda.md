# Connecter Google Agenda

Une fois ces étapes faites, un clic sur « Ajouter à l'agenda » (page Rendez-vous) crée l'événement
directement dans ton Google Agenda, sans mail d'invitation.

Il faut un « client OAuth » Google : c'est l'identité de l'appli auprès de Google. À faire une seule
fois, avec le compte Google dont tu veux l'agenda (theo.janny10@gmail.com). Compte ~10 minutes.

## 1. Créer le projet

1. Ouvre https://console.cloud.google.com/projectcreate
2. Nom du projet : `Gestionnaire de mails` → **Créer**. Vérifie en haut de la page que ce projet
   est bien sélectionné pour les étapes suivantes.

## 2. Activer l'API Google Agenda

1. Ouvre https://console.cloud.google.com/apis/library/calendar-json.googleapis.com
2. **Activer**.

## 3. Écran de consentement

1. Ouvre https://console.cloud.google.com/auth/overview → **Commencer**.
2. Nom de l'application : `Gestionnaire de mails` ; adresse d'assistance : ton adresse Gmail.
3. Audience : **Externe**.
4. Coordonnées : ton adresse Gmail. Accepte le règlement → **Créer**.

## 4. Passer l'appli « En production »

1. Ouvre https://console.cloud.google.com/auth/audience
2. **Publier l'application** → Confirmer.

Pourquoi : en mode « Test », Google retire l'autorisation au bout de 7 jours et il faudrait
reconnecter l'agenda chaque semaine. En production, elle reste valable. L'appli n'étant pas
vérifiée par Google, un avertissement s'affichera à la connexion (étape 7) : c'est normal pour
une appli personnelle, et tu es le seul à l'utiliser.

## 5. Créer le client OAuth

1. Ouvre https://console.cloud.google.com/auth/clients → **Créer un client**.
2. Type d'application : **Application Web**. Nom : `Gestionnaire de mails`.
3. **URI de redirection autorisés** → Ajouter un URI : `http://localhost:8080/google/retour`
4. **Créer**. Google affiche l'**ID client** et le **Code secret du client**.

## 6. Les mettre dans `.env`

Ajoute à la fin de `.env` (sans les envoyer à personne, ni dans le chat) :

```
GOOGLE_CLIENT_ID=xxxxxxxx.apps.googleusercontent.com
GOOGLE_CLIENT_SECRET=GOCSPX-xxxxxxxx
```

Puis redémarre l'interface (le conteneur relit `.env` au démarrage).

## 7. Connecter l'agenda

1. Sur **ce PC** (l'adresse de retour est `localhost`), ouvre http://localhost:8080/rendez-vous
2. **Connecter Google Agenda** → choisis ton compte Gmail.
3. « Google n'a pas validé cette application » → **Paramètres avancés** →
   **Accéder à Gestionnaire de mails (non sécurisé)**.
4. Coche l'accès à l'agenda → **Continuer**.

Tu reviens sur la page Rendez-vous avec « Google Agenda est connecté ».

## Ce que l'appli peut faire

Uniquement voir et gérer les **événements** de tes agendas (et lire ton adresse, pour l'afficher).
Elle n'a pas accès à tes mails par ce biais. Le jeton est stocké chiffré en base.

Pour retirer l'accès : bouton **Déconnecter** sur la page Rendez-vous, ou
https://myaccount.google.com/permissions.
