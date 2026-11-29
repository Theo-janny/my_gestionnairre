# La Machine IA est séparée du Serveur et sollicitée via une file

Aujourd'hui tout tourne sur le même PC, mais à terme un Serveur toujours allumé (synchro, base, interface) réveillera le PC à GPU par Wake-on-LAN uniquement quand il faut un LLM. Dès maintenant, le code ne parle donc à Ollama que par son URL réseau, et les tâches de tri et de rédaction passent par une file en base : quand la Machine IA est éteinte, les mails restent « non triés » et sont traités à son retour. Ce découplage coûte un peu de complexité aujourd'hui mais rend la migration vers le Serveur triviale (changer une URL, ajouter le réveil).

**Mise à jour du 29/11/2026** : c'est fait. Le Serveur Hestia sert l'interface et la file ; son service `reveil` allume le PC par Wake-on-LAN (API Freebox) à 03:00 quand des mails attendent, ou tout de suite sur demande confirmée, et le PC s'éteint seul une fois la file vide.
