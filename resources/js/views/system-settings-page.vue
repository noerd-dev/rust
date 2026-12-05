<script setup lang="ts">
import { __ } from '../runtime/i18n'
import DeleteSaveBar from '../components/detail/DeleteSaveBar.vue'
import DetailPage from '../components/detail/DetailPage.vue'
import ModalTitle from '../components/detail/ModalTitle.vue'
import TabContent from '../components/detail/TabContent.vue'

/** Setup → System Settings: the settings YAML form of the tenant, saved without a delete. */
</script>

<template>
    <DetailPage>
        <template #header>
            <ModalTitle>{{ __('System Settings') }}</ModalTitle>
        </template>

        <TabContent />

        <template #footer>
            <DeleteSaveBar :show-delete="false" />
        </template>
    </DetailPage>
</template>
