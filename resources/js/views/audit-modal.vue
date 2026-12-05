<script setup lang="ts">
import { useScreen } from '../composables/useScreen'
import { bus } from '../runtime/bus'
import { __ } from '../runtime/i18n'
import DetailPage from '../components/detail/DetailPage.vue'
import ModalTitle from '../components/detail/ModalTitle.vue'
import AuditTable from '../components/detail/AuditTable.vue'
import Button from '../components/ui/Button.vue'

/** noerd::audit-modal: the change history of one record. */
const screen = useScreen()
</script>

<template>
    <DetailPage>
        <template #header>
            <ModalTitle>{{ __('Activity Log') }}</ModalTitle>
        </template>

        <div class="pb-8">
            <AuditTable :audits="screen.state.audits" :user-emails="screen.state.userEmails" />
        </div>

        <template #footer>
            <div class="ml-auto">
                <Button variant="secondary" @click="bus.dispatch('closeTopModal')">{{ __('Close') }}</Button>
            </div>
        </template>
    </DetailPage>
</template>
