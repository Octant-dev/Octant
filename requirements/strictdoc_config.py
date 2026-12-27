"""How StrictDoc shows Octant's requirements: strictdoc export requirements"""
# Copyright (c) 2026 Arturo de los Rios.
# Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.

from strictdoc.core.project_config import ProjectConfig, ProjectFeature


def create_config():
    return ProjectConfig(
        project_title="Octant",
        project_features=[
            ProjectFeature.TABLE_SCREEN,
            ProjectFeature.TRACEABILITY_SCREEN,
        ],
    )
