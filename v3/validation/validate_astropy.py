"""Validation croisée numérique de `uv-core` contre `astropy.cosmology`.

Objectif :
- Générer ou vérifier des jeux de référence (ΛCDM plat, ouvert, fermé, w0waCDM)
  pour d_C(z), d_L(z), d_A(z), t_L(z) et le volume comobile.
- Garantir un écart relatif < 1e-9 entre le moteur Rust et Astropy.
"""


def main() -> None:
    raise NotImplementedError(
        "À implémenter : génération des fixtures Astropy et comparaison avec uv-core."
    )


if __name__ == "__main__":
    main()
