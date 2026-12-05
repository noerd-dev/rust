<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../composables/useScreen'
import { __ } from '../runtime/i18n'
import NoerdScreen from '../components/NoerdScreen.vue'
import ActionMenu from '../components/ui/ActionMenu.vue'
import ActionMenuItem from '../components/ui/ActionMenuItem.vue'
import DeleteSaveBar from '../components/detail/DeleteSaveBar.vue'
import DetailGrid from '../components/detail/DetailGrid.vue'
import DetailPage from '../components/detail/DetailPage.vue'
import ModalTitle from '../components/detail/ModalTitle.vue'
import TabPanel from '../components/detail/TabPanel.vue'
import TabPanels from '../components/detail/TabPanels.vue'
import Tabs from '../components/detail/Tabs.vue'
import type { PageProps } from '../components/detail/types'

/**
 * noerd::noerd-user-page: the user page of the setup app — the embedded user
 * detail in tab 1, the password form in tab 2, the account deletion in the
 * tab bar's action menu.
 */
const screen = useScreen()
const props = computed(() => screen.props.value as PageProps)
const passwordForm = computed(() => (screen.props.value as Record<string, any>).passwordForm as { name: string; params: Record<string, unknown> } | null)

function deleteAccount(): void {
    if (window.confirm(__('Delete this account for good? It loses the access to every tenant.'))) {
        void screen.call('deleteAccount')
    }
}
</script>

<template>
    <DetailPage>
        <template #header>
            <ModalTitle>{{ props.page.modalTitle }}</ModalTitle>
        </template>

        <DetailGrid>
            <Tabs :tabs="props.form?.tabs ?? []">
                <template v-if="screen.state.accountDeletable" #actions>
                    <ActionMenu :label="__('Actions')">
                        <ActionMenuItem @click="deleteAccount">{{ __('Delete Account') }}</ActionMenuItem>
                    </ActionMenu>
                </template>
            </Tabs>

            <TabPanels>
                <TabPanel :number="1">
                    <NoerdScreen
                        v-if="props.embeddedDetail"
                        key="embedded-detail"
                        :payload="props.embeddedDetail"
                    />
                </TabPanel>

                <TabPanel :number="2">
                    <div v-if="passwordForm" class="max-w-xl">
                        <NoerdScreen :name="passwordForm.name" :params="passwordForm.params" />
                    </div>
                </TabPanel>
            </TabPanels>
        </DetailGrid>

        <template #footer>
            <DeleteSaveBar />
        </template>
    </DetailPage>
</template>
