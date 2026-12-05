<script setup lang="ts">
import { useScreen } from '../composables/useScreen'
import { __ } from '../runtime/i18n'
import NoerdScreen from '../components/NoerdScreen.vue'
import DetailPage from '../components/detail/DetailPage.vue'
import ModalTitle from '../components/detail/ModalTitle.vue'
import Box from '../components/ui/Box.vue'

/** Wrapper page of the tenant creation: the form is a nested screen. */
const screen = useScreen()
</script>

<template>
    <DetailPage>
        <template #header>
            <ModalTitle>{{ __('Create New Tenant') }}</ModalTitle>
        </template>

        <Box>
            <div class="max-w-xl">
                <NoerdScreen :payload="screen.props.value.form" />
            </div>
        </Box>
    </DetailPage>
</template>
